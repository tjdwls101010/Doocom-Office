import AppKit
import DesignSystem
import DoocomKit

/// 본문 옆에 띄우는 모양 창의 판. 옮길 수 있고, 떠 있는 동안에도 본문을 굴려 볼 수 있다.
@MainActor
final class LivePanel: NSPanel {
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

    /// 고른 글을 가리지 않는 자리(왼쪽 아래 모서리). 오른쪽, 왼쪽, 아래, 위의 차례로 찾고, 어디에도 없으면 가장 덜 가리는 곳이다. 모두 화면의 좌표다.
    static func place(_ size: CGSize, beside target: CGRect, on screen: CGRect, remembered: CGPoint? = nil) -> CGPoint {
        let gap: CGFloat = 20
        func held(_ point: CGPoint) -> CGRect {
            CGRect(x: max(screen.minX, min(point.x, screen.maxX - size.width)), y: max(screen.minY, min(point.y, screen.maxY - size.height)), width: size.width, height: size.height)
        }
        let top = target.maxY - size.height
        let beside = [
            CGPoint(x: target.maxX + gap, y: top), CGPoint(x: target.minX - gap - size.width, y: top), CGPoint(x: target.midX - size.width / 2, y: target.minY - gap - size.height),
            CGPoint(x: target.midX - size.width / 2, y: target.maxY + gap),
        ]
        let places = ([remembered].compactMap { $0 } + beside).map(held)
        func covered(_ own: CGRect) -> CGFloat {
            let shared = own.intersection(target)
            return shared.isNull ? 0 : shared.width * shared.height
        }
        return places.first { covered($0) == 0 }?.origin ?? places.min { covered($0) < covered($1) }!.origin
    }
}

/// 창에서 고르는 값을 문서에 바로 입혀 보인다. 받을 때까지 문서의 기록과 저장할 내용은 그대로다.
@MainActor
final class LiveTrial {
    private unowned let owner: DocumentWindowController
    private let steps: () throws -> [EngineCall.Step]
    private let model: FormModel
    private var isWaiting = false
    private var last: [EngineOperation] = []

    /// 엔진이 시작하지 못하면 없다. 그러면 창은 전처럼 확인한 뒤에 바꾼다.
    init?(_ spec: DialogSpec, _ model: FormModel, for owner: DocumentWindowController) {
        guard owner.session.beginTrial(named: spec.title) else { return nil }
        (self.owner, self.model) = (owner, model)
        steps = { try spec.steps?(model) ?? model.steps }
    }

    /// 값이 바뀌었다. 한 번에 여러 칸이 바뀌어도 한 번만 입힌다.
    func changed() {
        guard !isWaiting else { return }
        isWaiting = true
        RunLoop.main.perform(inModes: [.common]) { [weak self] in MainActor.assumeIsolated { self?.catchUp() } }
    }

    private func catchUp() {
        guard isWaiting else { return }
        isWaiting = false
        do { try show() } catch { model.tell(error.localizedDescription) }
    }

    /// 지금 칸의 값을 입힌다. 붙들어 둔 곳과 그때의 상태에 하므로, 몇 번을 해도 쌓이지 않는다.
    func show() throws {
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
        isWaiting = false
        owner.session.endTrial(accepting: accepting)
        owner.pageView.refresh(scrollToCaret: false, contentChanged: true)
    }
}
