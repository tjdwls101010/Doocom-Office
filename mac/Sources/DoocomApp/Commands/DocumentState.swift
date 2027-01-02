import AppKit
import DoocomKit

/// 화면이 보여 주는 문서의 상태. 엔진에게 물어 한꺼번에 만든다.
struct DocumentState: Equatable {
    var engine = EngineState()
    /// 엔진에 등록된 명령
    var engineCommands: Set<EngineName> = []
    var place = Place()
    var context = SelectionContext()
    /// 고른 글의 글자 수. 커서만 있거나 개체를 골랐으면 없다.
    var picked: SelectionCount?
    /// 커서를 품은 필드
    var field: FieldEntry?
    /// 고른 개체에서 그림을 꺼낼 수 있는가
    var picture = PickedPicture.none
    /// 고른 곳의 글자 모양과 문단 모양. 열쇠는 `char.format`과 `para.format`의 `set` 안의 이름이다.
    var char = Properties()
    var para = Properties()
    /// 고른 곳의 스타일과 문단 머리의 종류. 섞였으면 `nil`이다.
    var style: String?
    var list: String?
    var styles: [StyleInfo] = []
    /// 디스크에 있는 문서인가. 이름을 바꾸거나 옮기거나 저장한 데로 돌아갈 수 있다.
    var hasFile = false
    /// 디스크의 파일을 마지막으로 쓴 때
    var saved: Date?
    var paper: Paper?
    var column: TextColumn?
    /// 속성 패널이 보일 때만 읽는, 고른 칸과 구역의 지금 값. 하나로 답할 수 없는 명령은 없다. `set` 안의 이름은 `set.`을 붙여 부른다.
    var details: [EngineName: Properties] = [:]
    /// 이 Mac에 없어 다른 것으로 그리는 글꼴. 창이 손이 쉴 때 다시 읽는다.
    var missingFonts: [MissingFont] = []
    /// 화면의 설정. 켜고 끄는 메뉴가 읽는다.
    var view = ViewOptions()
    /// 켜 두었더라도 창이 좁으면 숨는다. 지금 실제로 보이는가
    var panels = Panels()
    /// 틀린 낱말에 밑줄을 긋는가. 창이 아니라 앱의 설정이다.
    var spelling = true
    var canUpdate = false
    /// 마음대로 고치거나 저장하거나 열 수 없는 문서인 까닭
    var bound: Bound?
    /// 이 윈도우에 탭으로 묶인 문서의 수와, 열린 문서 윈도우의 수
    var tabs = 1
    var windows = 1
    /// 지난 때와 비교하는 중인가
    var isComparing = false
    /// 비교의 바뀐 곳이나 두컴 AI의 확인할 곳이 있다.
    var hasChanges = false
    var zoom: CGFloat = 1
    /// 지금 화면이 보일 수 있는 배율
    var zoomRange: ClosedRange<CGFloat> = PageView.zoomRange
    /// 사이드바에 보이는 장
    var pane = SidebarView.Pane.outline
    /// 보고 있는 쪽(1부터). 본문에서는 커서가 있는 쪽, 모든 쪽 보기에서는 고른 쪽이다.
    var page = 1
    /// 배율이 창의 무엇을 따르는가
    var fit = PageView.Fit.none

    /// 떠서 고르는 값을 입혀 보이는 모양 창의 이름
    var trying: String?
    var isTrying: Bool { trying != nil }
    /// 두컴 AI를 켰는가와, 닫아 둔 동안 답이 끝났는가
    var assist = AssistState()

    /// 지금 문서를 고칠 수 없는 까닭. 고칠 수 있으면 `nil`이다.
    var locked: String? { isTrying ? Need.trying : view.allPages ? Need.allPages : engine.editable ? nil : Need.readOnly }
    /// 이 글꼴을 대신 그리는 글꼴의 이름. 이 Mac에 있는 글꼴이면 `nil`이다.
    func substitute(for font: String?) -> String? {
        guard let own = missingFonts.first(where: { $0.font == font }) else { return nil }
        return own.drawnWith.map(FontCatalog.title) ?? "없음"
    }
    var hasSelection: Bool { context.selected.kind != .caret }
    /// 글자 단위로 적은 길이가 가리키는 크기
    var em: Double { char.points("size") ?? 10 }
}

/// 배포용, 읽기 전용, 암호. 상태줄에 늘 보인다. 모르고 고치다 저장할 때에야 알게 하지 않는다.
struct Bound: Equatable {
    let told: String
    /// 자리가 좁을 때의 말
    let short: String

    init?(isEditable: Bool, isFileLocked: Bool, lock: EngineState.Lock) {
        let all = !isEditable ? [("배포용 문서(읽기 전용)", "배포용")] : [isFileLocked ? ("읽기 전용 파일", "읽기 전용") : nil, lock.told.map { ($0, lock.short) }].compactMap { $0 }
        if all.isEmpty { return nil }
        (told, short) = (all.map(\.0).joined(separator: " · "), all.map(\.1).joined(separator: " · "))
    }
}

struct AssistState: Equatable {
    var isOn = false
    var hasNews = false
    var isWorking = false
    /// 아직 확인하지 않은 곳의 수
    var left = 0
}

struct Panels: Equatable {
    var sidebar = true
    var inspector = false
    /// 두컴 AI. 창이 넉넉하면 속성 패널의 오른쪽에 함께 보인다.
    var assist = false
    /// 창이 좁아 두컴 AI가 본문 위에 겹친다.
    var floats = false

    enum Part: CaseIterable { case sidebar, inspector, assist }

    subscript(part: Part) -> Bool {
        get { switch part { case .sidebar: sidebar; case .inspector: inspector; case .assist: assist } }
        set { switch part { case .sidebar: sidebar = newValue; case .inspector: inspector = newValue; case .assist: assist = newValue } }
    }
    /// 오른쪽에 보이는 것들
    var right: Set<Part> { Set([.inspector, .assist].filter { self[$0] }) }
}

/// 창 하나의 모습. 창마다 다를 수 있고, 새 창은 마지막에 바꾼 것을 따른다.
struct ViewOptions: Equatable {
    var layout: ChromeLayout
    var ribbonOpen = true
    var sidebar: Bool
    var ruler = true
    /// 조판 부호와 투명 선. 문서를 살필 때만 켜는 것이라 다음 창에 넘기지 않는다.
    var marks = false
    /// 본문 대신 모든 쪽을 늘어놓는다. 잠깐 둘러보는 화면이라 다음 창에 넘기지 않는다.
    var allPages = false
    /// 두컴 AI를 열어 둔 창인가. 창마다의 것이라 다음 창에 넘기지 않는다.
    var assist = false
    var bareLines = false
    /// 여백의 줄 번호
    var lineNumbers = false
    /// 두 쪽을 나란히
    var spread = false
    /// 이어서 굴리지 않고 한 쪽(두 쪽 보기면 한 짝)씩 넘겨 본다.
    var paged = false
    /// 속성 패널을 열어 둔 구성들. 간결 구성에는 리본이 없으니 서식을 바꿀 곳이 처음부터 열려 있다.
    var inspectors: Set<ChromeLayout> = [.compact]
    /// 폭이 모자라 둘 중 하나만 보일 때 남길 판. 마지막에 연 것이다. 없으면 화면 구성이 정한다.
    var favored: Panel?
    /// 속성과 두컴 AI 가운데 마지막에 연 것. `favored`는 ⌘F로 연 사이드바가 차지하기도 해서 따로 기억한다.
    var latest = Panels.Part.assist

    enum Panel { case sidebar, inspector }

    init(layout: ChromeLayout = .ribbon, sidebar: Bool = true) { (self.layout, self.sidebar) = (layout, sidebar) }

    init(layout: ChromeLayout = .ribbon, sidebar: Bool = true, inspector: Bool) {
        self.init(layout: layout, sidebar: sidebar)
        self.inspector = inspector
    }

    /// 지금 구성에서 속성 패널을 열어 두었는가
    var inspector: Bool {
        get { inspectors.contains(layout) }
        set { if newValue { inspectors.insert(layout) } else { inspectors.remove(layout) } }
    }

    /// `old`에서 `new`로 바뀐 것만 옮겨 받는다. 다른 창이나 설정에서 그사이 바꾼 것은 그대로 둔다.
    mutating func take(_ new: ViewOptions, from old: ViewOptions) {
        func take<T: Equatable>(_ key: WritableKeyPath<ViewOptions, T>) { if new[keyPath: key] != old[keyPath: key] { self[keyPath: key] = new[keyPath: key] } }
        take(\.layout)
        take(\.ribbonOpen)
        take(\.sidebar)
        take(\.ruler)
        take(\.lineNumbers)
        take(\.spread)
        take(\.paged)
        inspectors.formUnion(new.inspectors.subtracting(old.inspectors))
        inspectors.subtract(old.inspectors.subtracting(new.inspectors))
    }
}
