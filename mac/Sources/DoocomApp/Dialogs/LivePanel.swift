import AppKit
import DesignSystem
import DoocomKit

/// 본문 옆에 띄우는 모양 창의 판. 옮길 수 있고, 떠 있는 동안에도 본문을 굴려 볼 수 있다.
@MainActor
final class LivePanel: NSPanel {
    /// ⌘W가 문서가 아니라 이 판을 닫아야 하면
    var onClose: (() -> Void)?
    /// Page Up과 Page Down이 굴릴 본문
    weak var page: PageView?

    init(_ view: NSView, title: String) {
        super.init(contentRect: view.frame, styleMask: [.titled, .fullSizeContentView], backing: .buffered, defer: true)
        // 제목은 창 안에 크게 적혀 있다. 화면을 읽어 줄 때와 창 목록에만 쓴다.
        self.title = title
        (titleVisibility, titlebarAppearsTransparent, isMovableByWindowBackground) = (.hidden, true, true)
        isReleasedWhenClosed = false
        collectionBehavior = .fullScreenAuxiliary
        contentView = view
    }

    override var canBecomeKey: Bool { true }

    override func sendEvent(_ event: NSEvent) {
        let ways: [UInt16: CGFloat] = [0x74: -1, 0x79: 1]
        if event.type == .keyDown, let way = ways[event.keyCode], let page { return page.scrollPage(way) }
        super.sendEvent(event)
    }

    // MARK: 메뉴의 되돌리기와 닫기

    // 키 창이라 이 둘을 먼저 받는다. AppKit에 맡기면 판의 빈 기록과 없는 닫기 단추 때문에 메뉴가 꺼진다.
    @objc func undo(_ sender: Any?) { page?.undo(sender) }
    @objc func redo(_ sender: Any?) { page?.redo(sender) }

    /// 칸에서 글을 치는 동안의 되돌리기는 그 글의 것이다. 문서 창과 같은 편집기를 쓴다.
    private lazy var ownEditor = FieldEditor.make()
    override func fieldEditor(_ createFlag: Bool, for object: Any?) -> NSText? { object is NSSecureTextField ? super.fieldEditor(createFlag, for: object) : ownEditor }

    override func performClose(_ sender: Any?) { if let onClose { onClose() } else { document?.performClose(sender) } }

    override func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        switch menuItem.action {
        case #selector(undo(_:)), #selector(redo(_:)): page?.validateMenuItem(menuItem) ?? false
        case #selector(performClose(_:)): document != nil
        default: super.validateMenuItem(menuItem)
        }
    }

    /// 이 판이 고치는 문서의 창
    var document: DocumentWindow? { page?.window as? DocumentWindow }

    // MARK: 탭

    /// 문서가 뒤의 탭으로 간 동안, 문서 창의 왼쪽 위에서 판의 왼쪽 위까지. 글쇠를 받고 있었는지도 적는다.
    private var away: (offset: CGPoint, isKey: Bool)?

    /// 딸린 창은 뒤로 간 탭을 따라 숨지 않는다. 다른 문서 위에 남지 않게 감추고, 돌아오면 있던 자리에 보인다. 칸에 친 것은 그대로다.
    func follow(_ window: NSWindow, isShown: Bool) {
        if !isShown, parent === window {
            away = (CGPoint(x: frame.minX - window.frame.minX, y: frame.maxY - window.frame.maxY), isKeyWindow)
            window.removeChildWindow(self)
            orderOut(nil)
        } else if isShown, let away {
            self.away = nil
            setFrameTopLeftPoint(CGPoint(x: window.frame.minX + away.offset.x, y: window.frame.maxY + away.offset.y))
            window.addChildWindow(self, ordered: .above)
            if away.isKey { makeKeyAndOrderFront(nil) } else { orderFront(nil) }
        }
    }

    // MARK: 자리

    /// 까닭을 보이느라 커지면 아래로 자란다. 단추가 화면 밖으로 밀리지 않게 올린다.
    override func setContentSize(_ size: NSSize) {
        super.setContentSize(size)
        guard let screen = screen?.visibleFrame, frame.minY < screen.minY else { return }
        setFrameOrigin(Self.held(frame, on: screen).origin)
    }

    /// 화면 안에 넣는다. 화면보다 크면 제목이 보이게 위를 맞춘다.
    private static func held(_ own: CGRect, on screen: CGRect) -> CGRect {
        CGRect(x: max(screen.minX, min(own.minX, screen.maxX - own.width)), y: min(max(own.minY, screen.minY), screen.maxY - own.height), width: own.width, height: own.height)
    }

    /// 고른 글을 가리지 않는 자리(왼쪽 아래 모서리). 사람이 옮겨 둔 자리(`remembered`)가 가리지 않으면 거기고, 아니면 오른쪽, 왼쪽, 아래, 위의 차례로 찾는다. 어디에도 없으면 가장 덜 가리는 곳이다. 모두 화면의 좌표고, `screens`의 첫째가 문서 창이 있는 화면이다.
    static func place(_ size: CGSize, beside target: CGRect, on screens: [CGRect], remembered: CGPoint? = nil) -> CGPoint {
        func shared(_ a: CGRect, _ b: CGRect) -> CGFloat {
            let own = a.intersection(b)
            return own.isNull ? 0 : own.width * own.height
        }
        guard let here = screens.first else { return .zero }
        let gap: CGFloat = 20
        let top = target.maxY - size.height
        let beside = [
            CGPoint(x: target.maxX + gap, y: top), CGPoint(x: target.minX - gap - size.width, y: top), CGPoint(x: target.midX - size.width / 2, y: target.minY - gap - size.height),
            CGPoint(x: target.midX - size.width / 2, y: target.maxY + gap),
        ]
        // 다른 화면에 옮겨 두었으면 그 화면에 둔다.
        let kept = remembered.map { point in
            let own = CGRect(origin: point, size: size)
            return held(own, on: screens.max { shared($0, own) < shared($1, own) } ?? here)
        }
        let places = [kept].compactMap { $0 } + beside.map { held(CGRect(origin: $0, size: size), on: here) }
        return places.first { shared($0, target) == 0 }?.origin ?? places.min { shared($0, target) < shared($1, target) }!.origin
    }
}

/// 창에서 고르는 값을 문서에 바로 입혀 보인다. 받을 때까지 문서의 기록과 저장할 내용은 그대로다.
@MainActor
final class LiveTrial {
    private unowned let owner: DocumentWindowController
    private let steps: () throws -> [EngineCall.Step]
    private let model: FormModel
    private var isWaiting = false
    /// 끝난 뒤에 늦게 온 값이 다음에 연 창의 문서에 들어가지 않게 한다.
    private var isEnded = false
    private var last: [EngineOperation] = []

    /// 엔진이 시작하지 못하면 없다. 그러면 창은 전처럼 확인한 뒤에 바꾼다.
    init?(_ spec: DialogSpec, _ model: FormModel, for owner: DocumentWindowController) {
        guard owner.session.beginTrial(named: spec.title) else { return nil }
        (self.owner, self.model) = (owner, model)
        steps = { try spec.steps?(model) ?? model.steps }
    }

    /// 값이 바뀌었다. 한 번에 여러 칸이 바뀌어도 한 번만 입힌다.
    func changed() {
        guard !isWaiting, !isEnded else { return }
        isWaiting = true
        RunLoop.main.perform(inModes: [.common]) { [weak self] in MainActor.assumeIsolated { self?.catchUp() } }
    }

    private func catchUp() {
        guard isWaiting, !isEnded else { return }
        isWaiting = false
        do { try show() } catch { model.tell(error.localizedDescription) }
    }

    /// 지금 칸의 값을 입힌다. 붙들어 둔 곳과 그때의 상태에 하므로, 몇 번을 해도 쌓이지 않는다.
    func show() throws {
        guard !isEnded else { return }
        isWaiting = false
        let (steps, state) = (try steps(), model.state)
        let call = EngineCall(steps.map(\.0)) { _ in steps }
        let operations = call.operations(state)
        guard operations != last else { return }
        // 고른 글이 없으면 글자 모양은 이어서 칠 글의 것이다.
        if state.context.selected.kind == .caret, let set = TypingFormat.set(for: call, state) { try owner.session.tryTyping(set) } else { try owner.session.tryOut(operations) }
        last = operations
        owner.pageView.refreshTrial()
    }

    func end(accepting: Bool) {
        isEnded = true
        // 그만뒀으면 고친 문서가 아니다.
        if owner.session.endTrial(accepting: accepting) { owner.pageView.refresh(scrollToCaret: false, contentChanged: true) } else {
            owner.pageView.refreshTrial()
            owner.pageView.refresh(scrollToCaret: false)
        }
    }
}
