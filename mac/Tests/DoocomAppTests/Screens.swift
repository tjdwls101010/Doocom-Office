import AppKit
import DesignSystem
import DoocomKit

@testable import DoocomApp

/// 엔진이 아직 주지 못하는 상태까지 채운 가짜 상태. 화면이 다 찼을 때의 모습을 본다.
extension DocumentState {
    static var sample: DocumentState {
        var state = DocumentState()
        state.engine = EngineState(modified: true, canUndo: true, page: 3, pages: 12, characters: 8431)
        state.engineCommands = Set(EngineName.allCases)
        state.place = Place(section: 1, line: 12, column: 8, from: "s1/p4@2", to: "s1/p4@9")
        state.char = Properties([
            "font": "함초롬바탕", "size_pt": 11, "ratio": 100, "spacing": 0, "relative_size": 100, "offset": 0, "bold": true, "italic": false, "underline": false,
            "strike": false, "outline": false, "shadow": false, "script": "none", "color": "#000000", "shade": "#ffe08a", "kerning": false,
        ])
        state.para = Properties([
            "align": "justify", "line_spacing": 160, "line_spacing_kind": "percent", "indent_pt": 10, "left_pt": 0, "right_pt": 0, "before_pt": 0, "after_pt": 4, "list": "none",
        ])
        state.style = "바탕글"
        state.styles = [
            StyleInfo(name: "바탕글", font: "함초롬바탕", sizePt: 10), StyleInfo(name: "본문", font: "함초롬바탕", sizePt: 11), StyleInfo(name: "개요 1", font: "맑은 고딕", sizePt: 16, bold: true),
            StyleInfo(name: "개요 2", font: "맑은 고딕", sizePt: 13, bold: true), StyleInfo(name: "머리말", font: "맑은 고딕", sizePt: 9, color: "#595959"), StyleInfo(name: "강조", kind: "character", font: "맑은 고딕", sizePt: 11, bold: true, color: "#1f5fbf"),
        ]
        state.paper = Paper(width: 595.28, height: 841.88, left: 85.04, right: 85.04, top: 56.68, bottom: 42.52, header: 42.52, footer: 42.52)
        return state
    }
}

/// 부른 것을 적어 두기만 하는 대역
@MainActor
final class FakeHost: CommandHost {
    var state: DocumentState
    var keymap = Keymap()
    let fonts = FontCatalog()
    var performed: [CommandID] = []
    var ran: [(EngineName, [String: JSONValue])] = []

    init(_ state: DocumentState = .sample) {
        self.state = state
        // 앱 객체가 없으면 단추가 동작을 보내지 못한다. 시험의 차례에 따라 아직 없을 수 있다.
        _ = NSApplication.shared
    }
    func perform(_ id: CommandID) { performed.append(id) }
    func run(_ call: EngineCall) { ran.append((call.command, call.arguments(state))) }
}

/// 창을 띄우지 않고 그린다. `DOOCOM_SCREENS`가 폴더를 가리키면 PNG로도 남긴다.
@MainActor
enum Screen {
    static let folder = ProcessInfo.processInfo.environment["DOOCOM_SCREENS"].map { URL(filePath: $0) }

    @discardableResult
    static func shoot(_ view: NSView, _ name: String, scale: CGFloat = 2) throws -> NSBitmapImageRep {
        view.layoutSubtreeIfNeeded()
        let size = view.bounds.size
        let image = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: Int(size.width * scale), pixelsHigh: Int(size.height * scale), bitsPerSample: 8, samplesPerPixel: 4,
            hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
        )!
        image.size = size
        view.cacheDisplay(in: view.bounds, to: image)
        if let folder {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try image.representation(using: .png, properties: [:])?.write(to: folder.appending(path: "\(name).png"))
        }
        return image
    }

    /// 보이는 것들 가운데 글이 잘리거나 형제끼리 겹친 곳
    static func faults(in root: NSView) -> [String] {
        root.layoutSubtreeIfNeeded()
        var out: [String] = []
        func name(_ view: NSView) -> String { "\(type(of: view)) “\((view as? NSButton)?.title ?? (view as? NSTextField)?.stringValue ?? view.accessibilityLabel() ?? "")”" }
        func walk(_ view: NSView) {
            guard !view.isHidden, view.frame.width > 0, view.frame.height > 0 else { return }
            if let label = view as? NSTextField, !label.isEditable, !label.stringValue.isEmpty, label.maximumNumberOfLines == 1, label.intrinsicContentSize.width > label.frame.width + 1 {
                out.append("잘린 글: \(name(label)) \(label.frame.width) < \(label.intrinsicContentSize.width)")
            }
            if let label = view as? NSTextField, !label.stringValue.isEmpty, label.frame.height < label.intrinsicContentSize.height - 1 { out.append("눌린 글: \(name(label)) 높이 \(label.frame.height)") }
            if view is NSButton, view.intrinsicContentSize.width > view.frame.width + 1 || view.intrinsicContentSize.height > view.frame.height + 1 { out.append("눌린 단추: \(name(view))") }
            // 스크롤 안의 것은 넘쳐도 된다.
            if view is NSScrollView { return }
            let shown = view.subviews.filter { !$0.isHidden && $0.frame.width > 0 && $0.frame.height > 0 && $0.alphaValue > 0 }
            for (index, one) in shown.enumerated() {
                if one is NSControl, !view.bounds.insetBy(dx: -1.5, dy: -1.5).contains(one.alignmentRect(forFrame: one.frame)) { out.append("밖으로 나감: \(name(one)) \(one.frame) / \(name(view)) \(view.bounds)") }
                for other in shown.dropFirst(index + 1) where one.alignmentRect(forFrame: one.frame).insetBy(dx: 1, dy: 1).intersects(other.alignmentRect(forFrame: other.frame).insetBy(dx: 1, dy: 1)) {
                    if one is NSControl || other is NSControl { out.append("겹침: \(name(one)) \(one.frame) × \(name(other)) \(other.frame)") }
                }
            }
            shown.forEach(walk)
        }
        walk(root)
        return out
    }

    static let appearances: [(String, NSAppearance.Name)] = [("light", .aqua), ("dark", .darkAqua)]
}

/// 개요와 찾은 곳까지 채운 대역. 쪽의 그림은 진짜 문서에서 온다.
@MainActor
final class FakeSource: SidebarSource {
    let session: EngineSession
    init(_ session: EngineSession) { self.session = session }
    var outline: [OutlineEntry]? = [
        OutlineEntry(at: "s1/p1", level: 1, text: "사업 개요", page: 1), OutlineEntry(at: "s1/p2", level: 2, text: "추진 배경", page: 1), OutlineEntry(at: "s1/p4", level: 2, text: "추진 목적과 지난 해 사업에서 얻은 교훈", page: 3),
        OutlineEntry(at: "s1/p9", level: 1, text: "세부 추진 계획", page: 5), OutlineEntry(at: "s1/p12", level: 2, text: "추진 일정", page: 6), OutlineEntry(at: "s1/p15", level: 3, text: "1분기", page: 6), OutlineEntry(at: "s1/p20", level: 1, text: "기대 효과", page: 11),
    ]
    var pageCount: Int { session.pageCount }
    func pageSize(_ page: Int) -> CGSize { session.pageSize(page) }
    func drawPage(_ page: Int, in context: CGContext) { session.draw(page: page, in: context) }
    func find(_ query: FindQuery) -> [Match] {
        [Match(from: "s1/p2@4", to: "s1/p2@6", page: 1, before: "가운데에 글자를 넣으면 뒤의 ", match: query.text, after: "가 밀리고, 줄이 넘치면 다음 줄로 내려간다."), Match(from: "s1/p2@9", to: "s1/p2@11", page: 1, before: "한글 문서를 열고 ", match: query.text, after: "치고")]
    }
    var findsPlainTextOnly = false
    var went: [String] = []
    func go(toPage page: Int) { went.append("쪽 \(page)") }
    func go(to address: String, _ end: String) { went.append(address) }
}

/// 문서 창 전체. 진짜 창과 같은 부품을 쓰고 상태만 가짜다.
@MainActor
struct FakeWindow {
    let window: NSWindow
    let workspace: WorkspaceView
    let host: FakeHost
    let source: FakeSource
    private let toolbar: WindowToolbar
    /// 문서를 열 때마다 글꼴을 모두 훑으므로 창마다 다시 열지 않는다. 그리기만 하는 창들이라 나눠 써도 된다.
    private static let session = Result {
        try EngineSession(opening: ProcessInfo.processInfo.environment["DOOCOM_SCREEN_DOCUMENT"].map { URL(filePath: $0) } ?? fixture("typing.hwpx"))
    }

    init(_ state: DocumentState, size: CGSize, appearance: NSAppearance.Name = .aqua) throws {
        let session = try Self.session.get()
        var state = state
        let page = PageView(session: session)
        page.setZoom(1)
        state.zoom = page.zoom
        host = FakeHost(state)
        source = FakeSource(session)
        workspace = WorkspaceView(page: page, host: host, source: source)
        toolbar = WindowToolbar(host: host, layout: state.view.layout)
        window = NSWindow(contentRect: CGRect(origin: .zero, size: size), styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: true)
        window.appearance = NSAppearance(named: appearance)
        window.title = "2026년 사업 추진 계획.hwpx"
        window.titlebarAppearsTransparent = true
        window.backgroundColor = Palette.chrome
        toolbar.fit(width: size.width)
        window.toolbar = toolbar.toolbar
        window.contentView = workspace
        window.setContentSize(size)
        frame.layoutSubtreeIfNeeded()
        workspace.followScroll()
        // 목록은 한 바퀴 돌아야 줄을 만든다.
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
    }

    /// 제목 막대까지 든 창의 틀
    var frame: NSView { workspace.superview! }
}
