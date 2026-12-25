//! 명령의 스키마에서 인자를 무작위로 만든다. 스키마가 말하는 꼴이면 무엇이든 나올 수 있고, 주소는 지금 문서에 있는 것에서 고른다. 명령이 늘면 저절로 함께 시험된다.

use doocom_engine::{Address, ObjectAddress, Session};
use doocom_model::{
    object::{Object, ShapeKind},
    position::Position,
};
use serde_json::{Map, Value, json};

/// 같은 씨앗이면 같은 차례다. 실패한 시험을 그대로 되풀이할 수 있다.
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, count: usize) -> usize {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize) % count.max(1)
    }

    pub fn pick<'a, T>(&mut self, own: &'a [T]) -> &'a T {
        &own[self.roll(own.len())]
    }

    pub fn often(&mut self, percent: usize) -> bool {
        self.roll(100) < percent
    }
}

pub struct Places {
    paragraphs: Vec<(doocom_model::position::ParagraphPath, usize)>,
    objects: Vec<ObjectAddress>,
    tables: Vec<ObjectAddress>,
    pictures: Vec<ObjectAddress>,
    shapes: Vec<ObjectAddress>,
    styles: Vec<String>,
    /// 필드를 가리키는 인자들
    fields: Vec<Value>,
    /// 문서에 나오는 글자들. 찾기가 늘 헛돌지 않게 한다.
    letters: Vec<String>,
}

impl Places {
    pub fn of(session: &Session) -> Places {
        let document = session.document();
        let mut out = Places {
            paragraphs: vec![],
            objects: vec![],
            tables: vec![],
            pictures: vec![],
            shapes: vec![],
            fields: vec![],
            letters: vec!["가".into()],
            styles: document.styles.named.iter().map(|own| own.name.clone()).collect(),
        };
        for own in session.fields(None, usize::MAX, None).unwrap().fields {
            if !own.name.is_empty() {
                out.fields.push(json!({ "name": own.name, "number": own.number }));
            }
            out.fields.push(json!({ "at": own.at }));
        }
        for (path, own) in document.every_paragraph() {
            for (offset, control) in own.controls() {
                let at = Position {
                    path: path.clone(),
                    offset,
                };
                if let Some(address) = ObjectAddress::of(document, &at) {
                    if control.table.is_some() {
                        out.tables.push(address.clone());
                    }
                    if let Some(Object::Shape(own)) = control.object.as_deref() {
                        match own.kind {
                            ShapeKind::Picture(_) => out.pictures.push(address.clone()),
                            _ => out.shapes.push(address.clone()),
                        }
                    }
                    out.objects.push(address);
                }
            }
            out.letters.extend(
                own.plain_text()
                    .chars()
                    .next()
                    .filter(|own| own.is_alphanumeric())
                    .map(String::from),
            );
            out.paragraphs.push((path, own.len()));
        }
        out
    }
}

/// 스키마에 맞는 인자 하나
pub fn arguments(session: &Session, places: &Places, schema: &Value, dice: &mut Dice) -> Value {
    let mut own = Maker {
        session,
        places,
        root: schema,
        dice,
    };
    let mut out = own.object(schema);
    // 두 주소가 아무 관계도 없으면 거의 늘 거절된다. 대개는 가까운 두 문단을 고른다.
    if let (Some(Value::String(from)), Some(Value::String(_))) = (out.get("from"), out.get("to"))
        && let Ok(from) = from.parse::<Address>()
        && own.dice.often(85)
    {
        let to = own.near(&from);
        out.insert("to".into(), json!(to));
    }
    // 한 줄 당기기는 넘친 문단이 드문 시험용 문서에서 거의 늘 거절된다. 대개는 첫 구역을 통째로 고르고 한도를 넉넉히 준다.
    if schema["properties"]["limit"].is_object() && own.dice.often(80) {
        let count = session.document().sections[0].paragraphs.len();
        let last = doocom_model::position::ParagraphPath::body(0, count - 1);
        let last = Address::of(session.document(), &last);
        out.extend(
            [
                ("from", json!("s1/p1")),
                ("to", json!(last)),
                ("inside", json!(true)),
                ("limit", json!(50)),
            ]
            .map(|(name, own)| (name.to_owned(), own)),
        );
    }
    Value::Object(out)
}

struct Maker<'a> {
    session: &'a Session,
    places: &'a Places,
    root: &'a Value,
    dice: &'a mut Dice,
}

impl Maker<'_> {
    fn near(&mut self, from: &Address) -> Address {
        let document = self.session.document();
        let Ok(path) = from.resolve(document) else {
            return from.clone();
        };
        let next = path.with_index(path.index() + self.dice.roll(3));
        let path = if document.paragraph(&next).is_some() {
            next
        } else {
            path
        };
        Address::of(document, &path)
    }

    fn object(&mut self, schema: &Value) -> Map<String, Value> {
        let mut out = Map::new();
        let required: Vec<&str> = schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        for (name, own) in schema["properties"].as_object().into_iter().flatten() {
            if required.contains(&&name[..]) || self.dice.often(30) {
                out.insert(name.clone(), self.named(name, own));
            }
        }
        out
    }

    fn named(&mut self, name: &str, schema: &Value) -> Value {
        match name {
            "style" | "base" | "next" | "replace_with" if self.dice.often(90) && !self.places.styles.is_empty() => {
                json!(self.dice.pick(&self.places.styles))
            }
            "object" if self.dice.often(60) => {
                let own = if self.dice.often(50) {
                    &self.places.pictures
                } else {
                    &self.places.shapes
                };
                if own.is_empty() {
                    self.object_address()
                } else {
                    json!(self.dice.pick(own))
                }
            }
            "field" if !self.places.fields.is_empty() && self.dice.often(90) => {
                self.dice.pick(&self.places.fields).clone()
            }
            "table" if !self.places.tables.is_empty() => json!(self.dice.pick(&self.places.tables)),
            "text" if self.dice.often(50) && schema["type"] == "string" => json!(self.dice.pick(&self.places.letters)),
            "html" => json!(self.dice.pick(&[
                "<p>가<b>나</b></p>",
                "<table><tr><td colspan=2>가<td rowspan=2>나<tr><td>다<td>라</table>",
                "<ul><li>가<ul><li>나</ul></ul>",
                "글만",
                "<div>"
            ])),
            "find" if self.dice.often(60) => json!({ "text": self.dice.pick(&self.places.letters) }),
            "data" | "image" => json!(super::PNG_TEXT),
            "native" => json!("doocom-clip-0-0"),
            "file" => json!("없는 파일.png"),
            _ => self.value(schema),
        }
    }

    fn value(&mut self, schema: &Value) -> Value {
        if let Some(name) = schema["$ref"].as_str().and_then(|own| own.strip_prefix("#/$defs/")) {
            return match name {
                "Address" => self.address(),
                "ObjectAddress" => self.object_address(),
                "CellRange" => self.cells(),
                _ => {
                    let root = self.root;
                    self.value(&root["$defs"][name])
                }
            };
        }
        if let Some(own) = schema.get("const") {
            return own.clone();
        }
        if let Some(own) = schema["enum"].as_array() {
            return self.dice.pick(own).clone();
        }
        for many in ["anyOf", "oneOf", "allOf"] {
            if let Some(own) = schema[many].as_array() {
                let own = self.dice.pick(own).clone();
                return self.value(&own);
            }
        }
        let kind = match &schema["type"] {
            Value::Array(kinds) => kinds[0].as_str(),
            kind => kind.as_str(),
        };
        match kind {
            Some("object") => Value::Object(self.object(schema)),
            Some("array") => {
                let count = self.dice.roll(4).max(schema["minItems"].as_u64().unwrap_or(0) as usize);
                (0..count).map(|_| self.value(&schema["items"])).collect()
            }
            Some("boolean") => json!(self.dice.often(50)),
            Some("integer") => {
                let least = schema["minimum"].as_i64().unwrap_or(-5);
                let most = schema["maximum"].as_i64().unwrap_or(5).min(least + 6);
                json!(least + self.dice.roll((most - least + 1) as usize) as i64)
            }
            Some("string") => self.string(schema),
            _ => Value::Null,
        }
    }

    fn string(&mut self, schema: &Value) -> Value {
        let pattern = schema["pattern"].as_str().unwrap_or("");
        if pattern.contains("pt|mm") {
            let size = [0, 1, 2, 5, 10, 17, 40, 100][self.dice.roll(8)];
            return json!(format!("{size}{}", self.dice.pick(&["pt", "mm", "pt"])));
        }
        if pattern.starts_with("^#") {
            return json!(self.dice.pick(&["#FF0000", "#00ff00", "#000000"]));
        }
        if schema["maxLength"] == 1 {
            return json!(self.dice.pick(&["●", ",", " ", "\t", "1"]));
        }
        json!(self.dice.pick(&[
            "가",
            "나다\n라",
            "",
            "a b,c",
            "\u{2028}",
            "이름",
            "끝\t탭",
            "😀",
            "1,200"
        ]))
    }

    fn address(&mut self) -> Value {
        let (path, length) = self.dice.pick(&self.places.paragraphs).clone();
        let mut own = Address::of(self.session.document(), &path);
        if self.dice.often(60) {
            own.offset = Some(self.dice.roll(length + 1));
        }
        json!(own)
    }

    fn object_address(&mut self) -> Value {
        match self.places.objects.is_empty() {
            true => json!("s1/p1/t1"),
            false => json!(self.dice.pick(&self.places.objects)),
        }
    }

    fn cells(&mut self) -> Value {
        let mut cell = || format!("r{}c{}", 1 + self.dice.roll(4), 1 + self.dice.roll(4));
        let (first, last) = (cell(), cell());
        json!(if self.dice.often(30) {
            first
        } else {
            format!("{first}:{last}")
        })
    }
}
