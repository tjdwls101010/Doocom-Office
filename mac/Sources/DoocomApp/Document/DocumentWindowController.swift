import AppKit
import DoocomKit

/// 문서 창: 쪽을 보여 주는 화면과 아래의 상태줄
@MainActor
final class DocumentWindowController: NSWindowController, PageViewDelegate {
    private let session: EngineSession
    private let status = NSTextField(labelWithString: "")
    let pageView: PageView

    init(session: EngineSession) {
        self.session = session
        pageView = PageView(session: session)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 960, height: 1000),
            styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: true
        )
        super.init(window: window)
        window.minSize = NSSize(width: 480, height: 320)
        window.tabbingMode = .preferred
        window.contentView = makeContent()
        window.center()
        shouldCascadeWindows = true
        window.initialFirstResponder = pageView
        pageView.delegate = self
        pageViewDidChange()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private func makeContent() -> NSView {
        let scroll = NSScrollView()
        scroll.documentView = pageView
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = true
        scroll.backgroundColor = .underPageBackgroundColor
        status.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
        status.textColor = .secondaryLabelColor
        status.lineBreakMode = .byTruncatingTail
        let line = NSBox()
        line.boxType = .separator
        let content = NSView()
        for view in [scroll, line, status] {
            view.translatesAutoresizingMaskIntoConstraints = false
            content.addSubview(view)
        }
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: content.topAnchor),
            scroll.leadingAnchor.constraint(equalTo: content.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            line.topAnchor.constraint(equalTo: scroll.bottomAnchor),
            line.leadingAnchor.constraint(equalTo: content.leadingAnchor),
            line.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            status.topAnchor.constraint(equalTo: line.bottomAnchor, constant: 5),
            status.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 14),
            status.trailingAnchor.constraint(lessThanOrEqualTo: content.trailingAnchor, constant: -14),
            status.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -5),
        ])
        return content
    }

    func pageViewDidChange() {
        guard let state = session.state else { return }
        status.stringValue = "\(state.page) / \(state.pages) 쪽    \(state.characters.formatted())자"
        // 되돌려서 처음 내용이 되면 고치지 않은 문서다.
        document?.updateChangeCount(state.modified ? .changeDone : .changeCleared)
    }

    func pageView(_ view: PageView, refused reason: String) {
        NSSound.beep()
        status.stringValue = reason
    }
}
