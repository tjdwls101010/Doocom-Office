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
    /// 한 뒤의 상태에서 상태줄에 보일 말
    let tells: (@Sendable (DocumentState) -> String?)?

    init(
        _ id: CommandID, _ title: String, _ english: String, _ terms: [String] = [], icon: Icon? = nil, _ menu: MenuPlace, _ action: Action,
        keys: [DefaultShortcut] = [], needs: [Need] = [], check: (@Sendable (DocumentState) -> NSControl.StateValue)? = nil,
        tells: (@Sendable (DocumentState) -> String?)? = nil
    ) {
        (self.id, self.title, self.english, self.terms, self.icon) = (id, title, english, terms, icon)
        (self.menu, self.action, self.keys, self.needs, self.check, self.tells) = (menu, action, keys, needs, check, tells)
    }

    /// 메뉴 밖에서 보일 이름. 메뉴에서 대화상자를 뜻하는 말줄임표를 뺀다.
    var name: String { title.hasSuffix("…") ? String(title.dropLast()) : title }

    /// 지금 무엇을 할지까지 말하는 이름: `되돌리기: 셀 합치기`
    ///
    /// 스타일은 번호가 아니라 그 문서에서의 이름이다.
    func name(in state: DocumentState) -> String {
        if case .style(let number)? = needs.first, state.styles.indices.contains(number - 1) { return state.styles[number - 1].name }
        let own = needs.contains(.undo) ? state.trying ?? state.engine.undoName : needs.contains(.redo) ? state.engine.redoName : nil
        return own.map { "\(name): \($0)" } ?? name
    }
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
    /// 대화상자를 연다. 확인을 눌렀을 때 부를 명령 가운데 하나라도 엔진에 없으면 열지 않는다.
    case dialog(DialogID, engine: [EngineName])
    /// 창이나 앱이 스스로 하는 일
    case screen(ScreenAction)
    /// AppKit이 응답 사슬에서 처리하고 켜고 끄는 것
    case system(Selector)

    var engineCommands: [EngineName] {
        switch self {
        case .engine(let call): call.commands
        case .dialog(_, let engine): engine
        case .screen, .system: []
        }
    }
}

/// 엔진에 시킬 일. 명령이 여럿이면 되돌리기 한 번으로 묶인다.
struct EngineCall: Sendable {
    typealias Step = (EngineName, [String: JSONValue])

    let commands: [EngineName]
    /// 되돌리기가 말할 이름. 없으면 엔진이 첫 명령의 이름을 쓴다.
    private(set) var name: String?
    private let steps: @Sendable (DocumentState) -> [Step]

    init(_ commands: [EngineName], steps: @escaping @Sendable (DocumentState) -> [Step]) { (self.commands, self.steps) = (commands, steps) }

    init(_ command: EngineName, _ params: @escaping @Sendable (DocumentState) -> [String: JSONValue]) { self.init([command]) { [(command, params($0))] } }

    init(_ command: EngineName, with params: [String: JSONValue] = [:]) { self.init(command) { _ in params } }

    /// 이름을 정한 것. 이미 있으면 그대로 둔다: 부른 자리가 더 잘 안다.
    func named(_ name: String) -> EngineCall {
        var own = self
        own.name = own.name ?? name
        return own
    }

    /// 고른 곳의 주소까지 채운 것
    func operations(_ state: DocumentState) -> [EngineOperation] {
        steps(state).map { command, params in EngineOperation(command.rawValue, params.merging(command.place(state)) { own, _ in own }) }
    }
}

/// 창이나 앱이 하는 일. 문서를 바꾸지 않거나, 전용 C 함수로 바꾼다.
enum ScreenAction: Equatable, Sendable {
    case start, templates, share, print, exportPDF, exportPNG, exportText(markdown: Bool), savePicture, saveAllPictures
    case extendSelection, copyFormat, pasteFormat, brushFormat, deleteWord(forward: Bool), deleteLine, deleteToLineEnd
    case find, findSelection, findNext, findPrevious, replace, commandPalette
    case toggleRibbon, setLayout(ChromeLayout), toggleSidebar, showPane(SidebarView.Pane), moveFocus(Int), toggleInspector, toggleAssist, assistSettings, toggleRuler, toggleLineNumbers, toggleMarks, toggleBareLines, toggleSpelling
    case zoomIn, zoomOut, zoomActual, zoomWidth, zoomPage, allPages, setSpread(Bool), togglePaged
    case selectBlock, selectRows, selectColumns
    case matchLooks
    case goToLatest
    case compareSaved, compareFile, nextDifference(Int), endComparing
    case nextMisspelling, suggestSpelling, showMissingFonts, openLink
    case stepTab(Int), detachTab, mergeWindows, closeOtherTabs, closeWindow
    case settings, about, update, shortcutHelp, website
}

enum ChromeLayout: String, CaseIterable, Sendable { case ribbon, compact }

/// 기능을 쓰려면 있어야 하는 것
enum Need: Equatable, Sendable {
    case selection, table, cells, object, figure, undo, redo
    /// 기록에서 이전 시점으로 가 있어 뒤에 남은 작업
    case later
    /// 파일로 꺼낼 수 있는 그림
    case picture
    /// 이 Mac에 없는 글꼴
    case missingFonts
    /// 디스크에 있는 문서
    case file
    /// 저장한 뒤로 고친 것
    case edited
    /// 지난 때와 비교하는 중
    case comparing
    /// 비교에서 바뀐 곳이나 두컴 AI가 고쳐 확인할 곳
    case changes
    /// 한 윈도우에 문서가 둘 이상
    case tabs
    /// 문서 윈도우가 둘 이상
    case windows
    /// 새 버전으로 바꿀 수 있는 앱. 묶음 없이 돌면 아니다.
    case updates
    /// 글을 넣을 자리. 고른 개체에는 없다.
    case writing
    /// 커서가 든 필드의 갈래(`FieldEntry.kind`)
    case field(String)
    /// 문서에 적힌 차례로 몇 번째 스타일(1부터)
    case style(Int)

    static let notReady = "아직 준비 중인 기능입니다"
    static let readOnly = "배포용 문서는 읽기만 할 수 있습니다"
    static let trying = "모양 대화상자에서 “설정”이나 “취소”를 클릭한 후 사용할 수 있습니다"
    static let allPages = "모든 쪽 보기에서는 사용할 수 없습니다. 쪽을 이중 클릭하면 해당 쪽으로 이동합니다"
    static let noCopies = "배포용 문서는 인쇄하거나 내보낼 수 없습니다"

    /// 갖춰지지 않았으면 그 이유. 그대로 사용자에게 보인다.
    func missing(in state: DocumentState) -> String? {
        let context = state.context
        return switch self {
        case .selection: state.hasSelection ? nil : "먼저 글을 선택하세요"
        case .table: context.table != nil ? nil : "커서가 표 안에 있을 때 사용할 수 있습니다"
        case .cells: context.selected.kind == .cells ? nil : "셀 블록을 설정하면 사용할 수 있습니다(F5)"
        case .object: context.object != nil || context.table != nil ? nil : "표나 그림을 선택하면 사용할 수 있습니다"
        case .figure: context.object != nil ? nil : "그림이나 도형을 선택하면 사용할 수 있습니다"
        case .picture:
            switch state.picture {
            case .found: nil
            case .none: "그림을 선택하면 사용할 수 있습니다"
            case .empty(let reason): reason
            }
        case .writing: context.isObjectPicked ? "글을 선택하거나 글 안에 커서를 두면 사용할 수 있습니다" : nil
        case .field(let kind): state.field?.kind == kind ? nil : "커서가 \(["click_here": "누름틀", "hyperlink": "하이퍼링크"][kind] ?? "책갈피")에 있을 때 사용할 수 있습니다"
        case .undo: state.engine.canUndo ? nil : "되돌릴 것이 없습니다"
        case .missingFonts: state.missingFonts.isEmpty ? "이 문서의 글꼴은 모두 이 Mac에 있습니다" : nil
        case .file: state.hasFile ? nil : "아직 저장한 적이 없는 문서입니다"
        case .comparing: state.isComparing ? nil : "비교하는 동안 사용할 수 있습니다"
        case .changes: state.hasChanges ? nil : "비교하거나 두컴 AI가 고친 곳이 있을 때 사용할 수 있습니다"
        case .tabs: state.tabs > 1 ? nil : "이 윈도우에 문서가 하나뿐입니다"
        case .windows: state.windows > 1 ? nil : "문서 윈도우가 하나뿐입니다"
        case .updates: state.canUpdate ? nil : "이 방식으로 실행한 앱은 업데이트할 수 없습니다"
        case .edited: state.engine.modified ? nil : "저장한 뒤로 고친 것이 없습니다"
        case .redo: state.engine.canRedo ? nil : "다시 실행할 것이 없습니다"
        case .later: state.engine.leftBehind > 0 ? nil : "기록에서 이전 시점으로 이동하면 사용할 수 있습니다"
        case .style(let number): state.styles.count >= number ? nil : "이 문서에는 스타일이 \(state.styles.count)개 있습니다"
        }
    }
}

extension Command {
    /// 문서의 내용을 다른 꼴로 꺼내는 기능인가. 만든 이가 막아 둔 것이라 엔진도 거절한다.
    private var makesCopy: Bool {
        guard case .screen(let own) = action else { return false }
        return [.print, .exportPDF, .exportPNG, .exportText(markdown: false), .exportText(markdown: true), .savePicture, .saveAllPictures].contains(own)
    }

    /// 문서를 고치는 기능인가. 배포용 문서에서는 이것들을 끈다.
    private var changesDocument: Bool {
        switch action {
        case .engine: true
        // 문서 정보는 통계를 보려고도 연다.
        case .dialog(let dialog, _): ![.information, .goTo].contains(dialog)
        case .screen(let own): [.replace, .matchLooks, .pasteFormat, .brushFormat, .deleteWord(forward: true), .deleteWord(forward: false), .deleteLine, .deleteToLineEnd].contains(own)
        case .system(let selector): [#selector(NSText.cut(_:)), #selector(NSText.paste(_:)), #selector(NSText.delete(_:)), #selector(NSTextView.pasteAsPlainText(_:))].contains(selector)
        }
    }

    /// 모양 창이 떠 있을 때 부르면
    enum WhileTrying {
        /// 보기만 바꾸므로 그대로 한다.
        case goes
        /// 보이는 대로 받은 뒤에 한다. 인쇄한 것이 화면과 달라서는 안 된다.
        case settles
        /// 창을 그만둔다.
        case cancels
        /// 창을 닫아야 할 수 있다.
        case waits
    }

    var whileTrying: WhileTrying {
        if needs.contains(.undo) { return .cancels }
        if makesCopy { return .settles }
        if case .system(let selector) = action {
            // 앱과 창의 일은 그대로 한다. 닫거나 끝내려는 것은 문서가 막고 묻는다.
            if [#selector(NSDocument.save(_:) as (NSDocument) -> (Any?) -> Void), #selector(NSDocument.saveAs(_:)), #selector(NSDocument.duplicate(_:))].contains(selector) { return .settles }
            // 입혀 보던 것도 버릴 것이다. 먼저 정하게 한다.
            if selector == #selector(NSDocument.revertToSaved(_:)) { return .waits }
            return changesDocument || needs.contains(.redo) || selector == #selector(NSResponder.selectAll(_:)) ? .waits : .goes
        }
        guard case .screen(let own) = action else { return .waits }
        return switch own {
        // 보이는 대로 저장해서 넘긴다.
        case .share: .settles
        case .start, .templates, .settings, .about, .update, .shortcutHelp, .website, .toggleRibbon, .setLayout, .toggleSidebar, .showPane, .moveFocus, .toggleInspector, .toggleAssist, .assistSettings, .toggleRuler, .toggleLineNumbers, .toggleMarks, .toggleBareLines, .toggleSpelling, .zoomIn, .zoomOut, .zoomActual, .zoomWidth, .zoomPage, .allPages, .setSpread, .togglePaged, .showMissingFonts, .stepTab, .detachTab, .mergeWindows, .closeOtherTabs, .closeWindow: .goes
        default: .waits
        }
    }

    /// 모든 쪽 보기에서도 하는 일인가: 파일과 되돌리기와 보기, 그리고 한 곳으로 가는 것. 커서가 보이지 않으므로 고른 곳에 하는 일은 하지 않는다.
    private var worksOnAllPages: Bool {
        if needs.contains(.picture) { return false }
        if needs.contains(.undo) || needs.contains(.redo) || makesCopy { return true }
        return switch action {
        case .engine: false
        case .dialog(let own, _): [.information, .goTo].contains(own)
        case .system(let selector): !changesDocument && ![#selector(NSText.copy(_:)), #selector(NSResponder.selectAll(_:))].contains(selector)
        case .screen(let own):
            switch own {
            case .start, .templates, .share, .settings, .about, .update, .shortcutHelp, .website, .toggleRibbon, .setLayout, .toggleSidebar, .showPane, .moveFocus, .toggleInspector, .toggleAssist, .assistSettings, .toggleSpelling, .zoomIn, .zoomOut, .allPages, .setSpread, .togglePaged, .find, .findNext, .findPrevious, .commandPalette, .nextMisspelling, .showMissingFonts, .goToLatest, .compareSaved, .compareFile, .nextDifference, .endComparing, .stepTab, .detachTab, .mergeWindows, .closeOtherTabs, .closeWindow: true
            default: false
            }
        }
    }

    /// 지금 쓸 수 없는 이유. 쓸 수 있으면 `nil`이다.
    func unavailable(in state: DocumentState) -> String? {
        if !state.engineCommands.isSuperset(of: action.engineCommands) { return Need.notReady }
        if state.isTrying {
            switch whileTrying {
            case .waits: return Need.trying
            case .cancels: return nil
            case .goes, .settles: break
            }
        }
        if state.view.allPages, !worksOnAllPages { return Need.allPages }
        if !state.engine.editable, changesDocument { return Need.readOnly }
        if !state.engine.editable, makesCopy { return Need.noCopies }
        return needs.lazy.compactMap { $0.missing(in: state) }.first
    }
}
