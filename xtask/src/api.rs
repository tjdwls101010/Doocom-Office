//! crate가 밖으로 내보내는 이름의 목록을 소스에서 뽑는다.
//!
//! 성진: 매크로가 만들어 내는 공개 항목은 보지 못한다. 그런 입구가 생기면 nightly의 rustdoc JSON으로 바꾼다.

use anyhow::{Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use syn::{Attribute, Fields, ImplItem, Item, UseTree, Visibility};

/// 모두가 쓰는 어휘라 모듈째 공개하는 crate
const VOCABULARY: [&str; 2] = ["geom", "model"];

pub struct Api {
    /// api.txt에 적는 줄. 정렬돼 있다.
    pub names: BTreeSet<String>,
    /// 입구 규칙을 어긴 곳
    pub violations: Vec<String>,
}

pub fn api_file(crate_dir: &Path) -> PathBuf {
    crate_dir.join("api.txt")
}

pub fn update(root: &Path) -> Result<()> {
    for dir in crate_dirs(root)? {
        let names = read(&dir)?.names;
        let text: String = names.iter().map(|name| format!("{name}\n")).collect();
        fs::write(api_file(&dir), text)?;
    }
    Ok(())
}

pub fn crate_dirs(root: &Path) -> Result<Vec<PathBuf>> {
    let crates = root.join("crates");
    let mut dirs: Vec<PathBuf> = fs::read_dir(&crates)
        .with_context(|| format!("{}를 읽지 못했다", crates.display()))?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<_>>()?;
    dirs.retain(|dir| dir.join("Cargo.toml").is_file());
    dirs.sort();
    Ok(dirs)
}

pub fn read(crate_dir: &Path) -> Result<Api> {
    let name = crate_dir.file_name().unwrap_or_default().to_string_lossy();
    let mut source = Source::default();
    source.load(&crate_dir.join("src/lib.rs"), &crate_dir.join("src"), &[])?;
    let mut api = Api {
        names: BTreeSet::new(),
        violations: source.violations.clone(),
    };
    source.export(&[], VOCABULARY.contains(&&*name), "", &mut api);
    Ok(api)
}

type ModulePath = Vec<String>;

#[derive(Default)]
struct Source {
    modules: BTreeMap<ModulePath, Vec<Item>>,
    /// 타입 이름 → 공개된 연관 항목
    associated: BTreeMap<String, BTreeSet<String>>,
    violations: Vec<String>,
}

impl Source {
    fn load(&mut self, file: &Path, submodule_dir: &Path, path: &[String]) -> Result<()> {
        let text = fs::read_to_string(file).with_context(|| format!("{}를 읽지 못했다", file.display()))?;
        let parsed = syn::parse_file(&text).with_context(|| format!("{}를 해석하지 못했다", file.display()))?;
        self.add_items(parsed.items, file, submodule_dir, path)
    }

    fn add_items(&mut self, items: Vec<Item>, file: &Path, submodule_dir: &Path, path: &[String]) -> Result<()> {
        let mut kept = Vec::new();
        for mut item in items {
            for attribute in attributes(&item) {
                self.check_attribute(attribute, file);
            }
            if let Item::Impl(block) = &item {
                self.add_impl(block, file);
            }
            if let Item::Mod(module) = &mut item {
                let name = module.ident.to_string();
                let child = [path, std::slice::from_ref(&name)].concat();
                let child_dir = submodule_dir.join(&name);
                if let Some((_, items)) = module.content.take() {
                    self.add_items(items, file, &child_dir, &child)?;
                } else {
                    let flat = submodule_dir.join(format!("{name}.rs"));
                    let file = if flat.is_file() { flat } else { child_dir.join("mod.rs") };
                    self.load(&file, &child_dir, &child)?;
                }
            }
            kept.push(item);
        }
        self.modules.insert(path.to_vec(), kept);
        Ok(())
    }

    fn check_attribute(&mut self, attribute: &Attribute, file: &Path) {
        let syn::Meta::List(list) = &attribute.meta else {
            if attribute.path().is_ident("test") {
                self.violations
                    .push(format!("{}: 시험은 crate의 tests/에 둔다", file.display()));
            }
            return;
        };
        let words: Vec<String> = list
            .tokens
            .to_string()
            .split(|c: char| !c.is_alphanumeric())
            .map(str::to_owned)
            .collect();
        let has = |word: &str| words.iter().any(|w| w == word);
        if list.path.is_ident("doc") && has("hidden") {
            self.violations.push(format!(
                "{}: doc(hidden)으로 입구 규칙을 우회하지 않는다",
                file.display()
            ));
        }
        if list.path.is_ident("cfg") && has("test") {
            self.violations.push(format!(
                "{}: 시험은 crate의 tests/에 두고 공개된 입구로 부른다",
                file.display()
            ));
        }
    }

    fn add_impl(&mut self, block: &syn::ItemImpl, file: &Path) {
        for item in &block.items {
            let (attributes, public) = match item {
                ImplItem::Fn(f) => (&f.attrs, is_public(&f.vis).then(|| format!("fn {{}}::{}", f.sig.ident))),
                ImplItem::Const(c) => (&c.attrs, is_public(&c.vis).then(|| format!("const {{}}::{}", c.ident))),
                _ => continue,
            };
            for attribute in attributes {
                self.check_attribute(attribute, file);
            }
            if let (Some(public), syn::Type::Path(ty)) = (public, &*block.self_ty)
                && let Some(last) = ty.path.segments.last()
            {
                self.associated
                    .entry(last.ident.to_string())
                    .or_default()
                    .insert(public);
            }
        }
    }

    /// `module`에서 공개된 것을 `prefix`를 붙여 적는다.
    fn export(&self, module: &[String], modules_allowed: bool, prefix: &str, api: &mut Api) {
        for item in self.modules.get(module).into_iter().flatten() {
            match item {
                Item::Use(item) if is_public(&item.vis) => self.export_use(module, &item.tree, &[], prefix, api),
                Item::Mod(item) if is_public(&item.vis) => {
                    if modules_allowed {
                        let child = [module, &[item.ident.to_string()]].concat();
                        self.export(&child, true, &format!("{prefix}{}::", item.ident), api);
                    } else {
                        api.violations.push(format!(
                            "`pub mod {}` 대신 `mod`로 두고 입구만 `pub use`로 내보낸다",
                            item.ident
                        ));
                    }
                }
                Item::Macro(item) if item.attrs.iter().any(|a| a.path().is_ident("macro_export")) => {
                    if let Some(name) = &item.ident {
                        api.names.insert(format!("macro {name}"));
                    }
                }
                _ => self.export_item(item, prefix, None, api),
            }
        }
    }

    fn export_use(&self, module: &[String], tree: &UseTree, before: &[String], prefix: &str, api: &mut Api) {
        match tree {
            UseTree::Path(path) => {
                let before = [before, &[path.ident.to_string()]].concat();
                self.export_use(module, &path.tree, &before, prefix, api);
            }
            UseTree::Group(group) => {
                for tree in &group.items {
                    self.export_use(module, tree, before, prefix, api);
                }
            }
            UseTree::Name(name) => self.export_named(module, before, &name.ident.to_string(), None, prefix, api),
            UseTree::Rename(name) => {
                self.export_named(
                    module,
                    before,
                    &name.ident.to_string(),
                    Some(name.rename.to_string()),
                    prefix,
                    api,
                );
            }
            UseTree::Glob(_) => api.violations.push(format!(
                "`pub use {}::*`: glob은 무엇을 내보내는지 드러나지 않는다. 이름을 적는다",
                before.join("::")
            )),
        }
    }

    /// `from`에 적힌 `use path::name [as rename]` 하나를 적는다.
    fn export_named(
        &self,
        from: &[String],
        path: &[String],
        name: &str,
        rename: Option<String>,
        prefix: &str,
        api: &mut Api,
    ) {
        let full = [path, &[name.to_owned()]].concat();
        let written = full.join("::") + &rename.as_ref().map(|r| format!(" as {r}")).unwrap_or_default();
        // 이 crate의 모듈을 통째로 다시 내보내면 그 안의 공개 항목이 모두 열린다.
        if self.resolve(from, &full).is_some() {
            api.violations
                .push(format!("`pub use {written}`: 모듈째 내보내지 않는다"));
            return;
        }
        let known = api.names.len() + api.violations.len();
        let shown = rename.as_deref().unwrap_or(name);
        if let Some(home) = self.resolve(from, path) {
            for item in self.modules.get(&home).into_iter().flatten() {
                match item {
                    // 지금 적고 있는 `use` 자신은 따라가지 않는다.
                    Item::Use(item) if home != from => {
                        self.follow_use(&home, &item.tree, &[], name, shown, prefix, api)
                    }
                    _ if item_name(item).as_deref() == Some(name) => self.export_item(item, prefix, Some(shown), api),
                    _ => {}
                }
            }
        }
        // 다른 crate에서 온 이름. 찾지 못했다고 조용히 빠뜨리지 않는다.
        if api.names.len() + api.violations.len() == known {
            api.names.insert(format!("use {prefix}{written}"));
        }
    }

    /// `home`이 다른 곳에서 가져와 다시 내보낸 `name`을 따라간다.
    #[allow(clippy::too_many_arguments)]
    fn follow_use(
        &self,
        home: &[String],
        tree: &UseTree,
        before: &[String],
        name: &str,
        shown: &str,
        prefix: &str,
        api: &mut Api,
    ) {
        match tree {
            UseTree::Path(path) => {
                let before = [before, &[path.ident.to_string()]].concat();
                self.follow_use(home, &path.tree, &before, name, shown, prefix, api);
            }
            UseTree::Group(group) => {
                for tree in &group.items {
                    self.follow_use(home, tree, before, name, shown, prefix, api);
                }
            }
            UseTree::Name(found) if found.ident == name => {
                self.export_named(home, before, name, Some(shown.to_owned()), prefix, api);
            }
            UseTree::Rename(found) if found.rename == name => {
                self.export_named(
                    home,
                    before,
                    &found.ident.to_string(),
                    Some(shown.to_owned()),
                    prefix,
                    api,
                );
            }
            _ => {}
        }
    }

    /// `from`에서 본 `path`가 이 crate의 모듈이면 그 절대 경로
    fn resolve(&self, from: &[String], path: &[String]) -> Option<ModulePath> {
        let mut at = match path.first().map(String::as_str) {
            Some("crate") => vec![],
            _ => from.to_vec(),
        };
        for segment in path {
            match segment.as_str() {
                "crate" | "self" => {}
                "super" => {
                    at.pop();
                }
                name => at.push(name.to_owned()),
            }
        }
        self.modules.contains_key(&at).then_some(at)
    }

    fn export_item(&self, item: &Item, prefix: &str, shown: Option<&str>, api: &mut Api) {
        let Some(name) = item_name(item) else { return };
        let shown = format!("{prefix}{}", shown.unwrap_or(&name));
        let line = match item {
            Item::Struct(i) if is_public(&i.vis) => format!("struct {shown}{}", public_fields(&i.fields)),
            Item::Enum(i) if is_public(&i.vis) => {
                format!(
                    "enum {shown} {{ {} }}",
                    join(i.variants.iter().map(|v| v.ident.to_string()))
                )
            }
            Item::Trait(i) if is_public(&i.vis) => {
                let members = i.items.iter().filter_map(|member| match member {
                    syn::TraitItem::Fn(f) => Some(f.sig.ident.to_string()),
                    syn::TraitItem::Const(c) => Some(c.ident.to_string()),
                    syn::TraitItem::Type(t) => Some(t.ident.to_string()),
                    _ => None,
                });
                format!("trait {shown} {{ {} }}", join(members))
            }
            Item::Union(i) if is_public(&i.vis) => format!("union {shown}"),
            Item::Fn(i) if is_public(&i.vis) => format!("fn {shown}"),
            Item::Const(i) if is_public(&i.vis) => format!("const {shown}"),
            Item::Static(i) if is_public(&i.vis) => format!("static {shown}"),
            Item::Type(i) if is_public(&i.vis) => format!("type {shown}"),
            _ => return,
        };
        api.names.insert(line);
        for associated in self.associated.get(&name).into_iter().flatten() {
            api.names.insert(associated.replacen("{}", &shown, 1));
        }
    }
}

fn is_public(visibility: &Visibility) -> bool {
    matches!(visibility, Visibility::Public(_))
}

fn join(names: impl Iterator<Item = String>) -> String {
    names.collect::<Vec<_>>().join(", ")
}

fn public_fields(fields: &Fields) -> String {
    let names = fields.iter().enumerate().filter(|(_, f)| is_public(&f.vis));
    let names = join(names.map(|(i, f)| f.ident.as_ref().map_or_else(|| i.to_string(), ToString::to_string)));
    if names.is_empty() {
        String::new()
    } else {
        format!(" {{ {names} }}")
    }
}

fn item_name(item: &Item) -> Option<String> {
    Some(match item {
        Item::Struct(i) => i.ident.to_string(),
        Item::Enum(i) => i.ident.to_string(),
        Item::Trait(i) => i.ident.to_string(),
        Item::Union(i) => i.ident.to_string(),
        Item::Fn(i) => i.sig.ident.to_string(),
        Item::Const(i) => i.ident.to_string(),
        Item::Static(i) => i.ident.to_string(),
        Item::Type(i) => i.ident.to_string(),
        _ => return None,
    })
}

fn attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Struct(i) => &i.attrs,
        Item::Enum(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        Item::Union(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::Const(i) => &i.attrs,
        Item::Static(i) => &i.attrs,
        Item::Type(i) => &i.attrs,
        Item::Mod(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        _ => &[],
    }
}
