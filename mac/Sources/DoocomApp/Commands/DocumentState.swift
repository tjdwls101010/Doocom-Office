import AppKit
import DoocomKit

/// 화면이 보여 주는 문서의 상태. 엔진에게 물어 한꺼번에 만든다.
struct DocumentState: Equatable {
    var engine = EngineState()
    /// 엔진에 등록된 명령
    var engineCommands: Set<EngineName> = []
    var place = Place()
    var context = SelectionContext()
    /// 커서를 품은 필드
    var field: FieldEntry?
    /// 고른 곳의 글자 모양과 문단 모양. 열쇠는 `char.format`과 `para.format`의 `set` 안의 이름이다.
    var char = Properties()
    var para = Properties()
    /// 고른 곳의 스타일과 문단 머리의 종류. 섞였으면 `nil`이다.
    var style: String?
    var list: String?
    var styles: [StyleInfo] = []
    var paper: Paper?
    /// 화면의 설정. 켜고 끄는 메뉴가 읽는다.
    var view = ViewOptions()
    /// 켜 두었더라도 창이 좁으면 숨는다. 지금 실제로 보이는가
    var panels = Panels()
    var zoom: CGFloat = 1

    var hasSelection: Bool { context.selected.kind != .caret }
    /// 글자 단위로 적은 길이가 가리키는 크기
    var em: Double { char.points("size") ?? 10 }
}

struct Panels: Equatable {
    var sidebar = true
    var inspector = false
}

struct ViewOptions: Equatable {
    var layout = ChromeLayout.ribbon
    var ribbonOpen = true
    var sidebar = true
    var inspector = false
    var ruler = true
    var spelling = true
    /// 폭이 모자라 둘 중 하나만 보일 때 남길 판. 마지막에 연 것이다. 없으면 화면 구성이 정한다.
    var favored: Panel?

    enum Panel { case sidebar, inspector }
}
