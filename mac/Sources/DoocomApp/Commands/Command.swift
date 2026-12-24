import AppKit
import DesignSystem
import DoocomKit

struct CommandID: Hashable, Sendable, ExpressibleByStringLiteral, CustomStringConvertible {
    let name: String
    init(_ name: String) { self.name = name }
    init(stringLiteral value: String) { name = value }
    var description: String { name }
}

/// 사용자가 부를 수 있는 기능 하나. 메뉴·리본·속성 패널·단축키·⌘K·문맥 메뉴·도움말이 모두 이것을 읽는다.
struct Command: Sendable {
    let id: CommandID
    let title: String
    let english: String
    /// 한컴에서 부르는 말과 다른 이름. ⌘K가 찾는다.
    let terms: [String]
    let icon: Icon?
    let menu: MenuPlace
    let action: Action
    let keys: [DefaultShortcut]
    let needs: [Need]
    /// 켜고 끄는 기능이 지금 켜져 있는가. 고른 곳 안에서 섞였으면 `.mixed`다.
    let check: (@Sendable (DocumentState) -> NSControl.StateValue)?

    init(
        _ id: CommandID, _ title: String, _ english: String, _ terms: [String] = [], icon: Icon? = nil, _ menu: MenuPlace, _ action: Action,
        keys: [DefaultShortcut] = [], needs: [Need] = [], check: (@Sendable (DocumentState) -> NSControl.StateValue)? = nil
    ) {
        (self.id, self.title, self.english, self.terms, self.icon) = (id, title, english, terms, icon)
        (self.menu, self.action, self.keys, self.needs, self.check) = (menu, action, keys, needs, check)
    }

    /// 메뉴 밖에서 보일 이름. 메뉴에서 대화상자를 뜻하는 말줄임표를 뺀다.
    var name: String { title.hasSuffix("…") ? String(title.dropLast()) : title }
}

enum MenuName: String, CaseIterable, Sendable {
    /// 앱 메뉴. 제목은 brand.toml의 이름이다.
    case app = "앱"
    case file = "파일"
    case edit = "편집"
    case view = "보기"
    case insert = "입력"
    case format = "서식"
    case page = "쪽"
    case table = "표"
    case tools = "도구"
    case window = "윈도우"
    case help = "도움말"
}

/// 메뉴에서의 자리. 같은 메뉴 안의 차례는 명령 표에 적힌 차례다.
struct MenuPlace: Sendable {
    let menu: MenuName
    /// 번호가 바뀌는 곳에 줄을 긋는다.
    let section: Int
    let submenu: String?

    static func at(_ menu: MenuName, _ section: Int, _ submenu: String? = nil) -> MenuPlace {
        MenuPlace(menu: menu, section: section, submenu: submenu)
    }

    /// `서식 › 글자 › 진하게`에서 앞부분
    var path: String { ([menu.rawValue] + (submenu.map { [$0] } ?? [])).joined(separator: " › ") }
}

enum Action: Sendable {
    /// 엔진의 명령을 바로 부른다.
    case engine(EngineCall)
    /// 대화상자를 연다. `engine`은 확인을 눌렀을 때 부를 명령이라, 엔진에 없으면 열지 않는다.
    case dialog(DialogID, engine: EngineName?)
    /// 창이나 앱이 스스로 하는 일
    case screen(ScreenAction)
    /// AppKit이 응답 사슬에서 처리하고 켜고 끄는 것
    case system(Selector)

    var engineCommand: EngineName? {
        switch self {
        case .engine(let call): call.command
        case .dialog(_, let engine): engine
        case .screen, .system: nil
        }
    }
}

/// 엔진의 명령 하나와, 지금 상태에서 그 인자를 만드는 법
struct EngineCall: Sendable {
    let command: EngineName
    let target: Target
    let params: @Sendable (DocumentState) -> [String: JSONValue]

    init(_ command: EngineName, on target: Target = .range, _ params: @escaping @Sendable (DocumentState) -> [String: JSONValue] = { _ in [:] }) {
        (self.command, self.target, self.params) = (command, target, params)
    }

    /// 인자가 상태에 달려 있지 않은 것
    init(_ command: EngineName, on target: Target = .range, with params: [String: JSONValue]) { self.init(command, on: target) { _ in params } }

    func arguments(_ state: DocumentState) -> [String: JSONValue] { params(state).merging(target.params(state)) { own, _ in own } }
}

/// 명령이 어디에 하는 일인가. 인자의 이름은 `text.insert`·`text.delete`와 같다.
enum Target: Sendable {
    /// 고른 범위. 고른 것이 없으면 커서의 자리다.
    case range
    case caret
    case table
    case object
    case document

    func params(_ state: DocumentState) -> [String: JSONValue] {
        switch self {
        case .range: ["from": .string(state.place.from), "to": .string(state.place.to)]
        case .caret: ["at": .string(state.place.to)]
        case .table: state.context.table.map { ["at": .string($0)] } ?? [:]
        case .object: state.context.object.map { ["at": .string($0.at)] } ?? [:]
        case .document: [:]
        }
    }
}

/// 창이나 앱이 하는 일. 문서를 바꾸지 않거나, 전용 C 함수로 바꾼다.
enum ScreenAction: Equatable, Sendable {
    case newDocument, closeStart, print, exportPDF
    case extendSelection, copyFormat
    case find, findNext, findPrevious, commandPalette
    case toggleRibbon, setLayout(ChromeLayout), toggleSidebar, toggleInspector, toggleRuler, toggleSpelling
    case zoomIn, zoomOut, zoomActual, zoomWidth, zoomPage
    case nextMisspelling
    case settings, about, shortcutHelp, website
}

enum ChromeLayout: String, CaseIterable, Sendable { case ribbon, compact }

/// 기능을 쓰려면 있어야 하는 것
enum Need: Equatable, Sendable {
    case selection, table, cells, object, picture, undo, redo
    /// 화면이 하는 일이지만 엔진의 도움이 있어야 하는 것
    case engine(EngineName)

    static let notReady = "아직 준비 중인 기능입니다"

    /// 갖춰지지 않았으면 그 이유. 그대로 사용자에게 보인다.
    func missing(in state: DocumentState) -> String? {
        switch self {
        case .selection: state.hasSelection ? nil : "먼저 글을 골라 주세요"
        case .table: state.context.table != nil ? nil : "커서가 표 안에 있을 때 쓸 수 있습니다"
        case .cells: state.context.cells != nil ? nil : "셀 블록을 잡은 뒤에 쓸 수 있습니다(F5)"
        case .object: state.context.object != nil ? nil : "그림이나 도형을 고른 뒤에 쓸 수 있습니다"
        case .picture: state.context.object?.kind == "picture" ? nil : "그림을 고른 뒤에 쓸 수 있습니다"
        case .undo: state.engine.canUndo ? nil : "되돌릴 것이 없습니다"
        case .redo: state.engine.canRedo ? nil : "다시 실행할 것이 없습니다"
        case .engine(let name): state.engineCommands.contains(name) ? nil : Self.notReady
        }
    }
}

extension Command {
    /// 지금 쓸 수 없는 이유. 쓸 수 있으면 `nil`이다.
    func unavailable(in state: DocumentState) -> String? {
        if let engine = action.engineCommand, !state.engineCommands.contains(engine) { return Need.notReady }
        return needs.lazy.compactMap { $0.missing(in: state) }.first
    }
}
