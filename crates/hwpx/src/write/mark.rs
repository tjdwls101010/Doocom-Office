//! 짝을 이루는 두 컨트롤(필드, 형광펜, 글자 스타일, 변경 추적). 끝을 적으려면 시작을 어떻게 적었는지 알아야 한다.

use super::control::Saving;
use crate::{
    field,
    header::{bit, color_text},
    paragraph::{Fragment, Place},
    shell::Shell,
    xml::Writer,
};
use doocom_model::{
    field::FieldKind,
    mark::ChangeKind,
    paragraph::{Control, ControlKind, Setting},
};

/// 새로 적은 시작. 짝의 이름표로 찾는다.
#[derive(Clone)]
pub enum Opened {
    Field {
        id: u32,
        kind: FieldKind,
    },
    Highlight,
    /// `insertBegin`이나 `deleteBegin`
    Changed {
        tag: &'static str,
        id: u32,
        change: u32,
        covers_break: bool,
    },
    /// 요소가 아니라 `run`이나 `t`의 속성
    Attribute(Place, String),
}

impl Saving<'_, '_> {
    /// 이 컨트롤이 새로 적은 짝의 끝인가
    pub fn closes_new(&self, control: &Control) -> bool {
        let known = control.pair.is_some_and(|pair| self.fresh.open.contains_key(&pair));
        known && !control.begins_pair()
    }

    /// 표시의 시작이나, 새로 적은 짝의 끝. 이 형식에 없는 것이면 `None`이다.
    pub fn paired(&mut self, control: &Control) -> Option<Fragment> {
        let pair = control.pair?;
        if control.begins_pair() {
            let opened = self.opened(control.setting.as_ref()?)?;
            self.fresh.open.insert(pair, opened);
        }
        let begins = control.begins_pair();
        let opened = self.fresh.open.get(&pair)?.clone();
        let mut writer = Writer { out: String::new() };
        let place = match opened {
            Opened::Attribute(place, own) => {
                return Some(Fragment {
                    place,
                    xml: own,
                    is_new: true,
                });
            }
            Opened::Highlight if begins => {
                let color = match &control.setting {
                    Some(Setting::Highlight(color)) => color_text(*color),
                    _ => return None,
                };
                writer.leaf("hp:markpenBegin", &[("color", &color)]);
                Place::Text
            }
            Opened::Highlight => {
                writer.leaf("hp:markpenEnd", &[]);
                Place::Text
            }
            Opened::Changed { tag, id, change, .. } if begins => {
                writer.leaf(&format!("hp:{tag}Begin"), &[("Id", &id), ("TcId", &change)]);
                Place::Text
            }
            Opened::Changed {
                tag,
                id,
                change,
                covers_break,
            } => {
                let end = bit(covers_break);
                writer.leaf(
                    &format!("hp:{tag}End"),
                    &[("Id", &id), ("TcId", &change), ("paraend", &end)],
                );
                Place::Text
            }
            Opened::Field { id, kind } if control.kind == ControlKind::FieldEnd => {
                let mut shell = Shell {
                    writer,
                    ..self.shell(control, id)
                };
                field::write_end(&mut shell, id, kind);
                writer = shell.writer;
                Place::Ctrl
            }
            Opened::Field { .. } => return None,
        };
        Some(Fragment {
            place,
            xml: self.fitted(writer.out),
            is_new: true,
        })
    }

    fn opened(&mut self, setting: &Setting) -> Option<Opened> {
        Some(match setting {
            Setting::Highlight(_) => Opened::Highlight,
            Setting::CharStyle(style) => {
                Opened::Attribute(Place::TextSpan, format!(r#" charStyleIDRef="{}""#, style.0))
            }
            Setting::Tracked(own) => {
                let tag = match own.kind {
                    ChangeKind::Inserted => "insert",
                    ChangeKind::Deleted => "delete",
                    ChangeKind::CharShape(_) => {
                        let change = self.fresh.tracking.id(own);
                        return Some(Opened::Attribute(Place::RunSpan, format!(r#" charTcId="{change}""#)));
                    }
                    // 문단 모양의 변경은 문단 요소의 속성이라 글의 구간이 아니다.
                    ChangeKind::ParaShape(_) => return None,
                };
                Opened::Changed {
                    tag,
                    id: self.fresh.ids.next(),
                    change: self.fresh.tracking.id(own),
                    covers_break: own.covers_break,
                }
            }
            _ => return None,
        })
    }
}
