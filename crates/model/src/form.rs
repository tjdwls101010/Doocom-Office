//! 양식 개체: 명령 단추, 선택 상자, 라디오 단추, 콤보 상자, 입력 상자

use crate::style::CharShapeId;
use doocom_geom::color::Color;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub kind: FormKind,
    pub name: String,
    pub group: String,
    /// 눌렀을 때 하는 일의 이름
    pub command: String,
    /// 보이는 글: 단추 옆의 글, 고른 항목, 입력한 글
    pub text: String,
    pub color: Color,
    pub background: Color,
    pub char_shape: CharShapeId,
    /// 둘레 글의 글자 모양을 따른다.
    pub follows_context: bool,
    pub auto_size: bool,
    pub word_wrap: bool,
    /// 탭 글쇠로 들어갈 수 있다.
    pub tab_stop: bool,
    pub tab_order: i32,
    pub enabled: bool,
    pub editable: bool,
    pub printable: bool,
    pub draws_frame: bool,
    /// 테두리의 번호. 두 형식이 같은 수로 적는다. 0은 테두리가 없는 것이다.
    pub border: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormKind {
    PushButton(Button),
    CheckBox(Button),
    RadioButton(Button),
    ComboBox {
        /// 펼쳤을 때 보이는 줄의 수
        rows: i32,
        width: i32,
        /// 목록에 없는 글을 쳐 넣을 수 있다.
        accepts_text: bool,
    },
    Edit(Edit),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Button {
    pub state: ButtonState,
    /// 하나만 고를 수 있는 라디오 단추들의 묶음
    pub radio_group: String,
    /// 셋째 상태(`Mixed`)를 가질 수 있다.
    pub three_states: bool,
    /// 배경색을 칠한다.
    pub opaque: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonState {
    #[default]
    Off,
    On,
    Mixed,
}

/// 입력 상자의 값. 번호로 둔 것은 두 형식의 차례가 같다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub multiple_lines: bool,
    /// 친 글자 대신 보일 글자
    pub password: String,
    pub max_length: u32,
    pub scroll_bars: ScrollBars,
    /// 탭 글쇠를 다음 개체로 가지 않고 글로 넣는다.
    pub inserts_tab: bool,
    pub numbers_only: bool,
    pub read_only: bool,
    pub alignment: EditAlignment,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollBars {
    #[default]
    None,
    Vertical,
    Horizontal,
    Both,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditAlignment {
    #[default]
    Left,
    Center,
    Right,
}
