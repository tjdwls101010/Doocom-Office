import AppKit
import QuickLookUI

/// Finder에서 스페이스를 눌렀을 때의 창
///
/// 모든 쪽을 PDF로 만들어 넘기면 387쪽 문서에서 4초 넘게 빈 화면이다. 화면에 들어오는 쪽만 그리면 0.3초에 첫 쪽이 나온다.
@objc(PreviewController)
final class PreviewController: NSViewController, @preconcurrency QLPreviewingController {
    override func loadView() { view = NSView(frame: NSRect(x: 0, y: 0, width: 800, height: 1000)) }

    func preparePreviewOfFile(at url: URL, completionHandler handler: @escaping ((any Error)?) -> Void) {
        let source = PageSource(url)
        let first = source.size(0)
        preferredContentSize = NSSize(width: 800, height: min(1000, 800 * first.height / max(first.width, 1)))
        let scroll = NSScrollView(frame: view.bounds)
        scroll.autoresizingMask = [.width, .height]
        (scroll.hasVerticalScroller, scroll.autohidesScrollers, scroll.backgroundColor) = (true, true, .underPageBackgroundColor)
        scroll.documentView = PageStack(source, width: scroll.contentSize.width)
        view.subviews = [scroll]
        scroll.documentView?.scroll(.zero)
        handler(nil)
    }
}

/// 쪽들을 세로로 늘어놓는다. 창의 너비에 맞춰 커지고, 보이는 쪽만 그린다.
final class PageStack: NSView {
    private static let gap: CGFloat = 12
    private let source: PageSource
    private var frames: [CGRect] = []

    init(_ source: PageSource, width: CGFloat) {
        self.source = source
        super.init(frame: NSRect(x: 0, y: 0, width: width, height: 0))
        autoresizingMask = [.width]
        arrange()
        setAccessibilityElement(true)
        setAccessibilityRole(.staticText)
        setAccessibilityLabel(source.reason ?? "문서 미리 보기, \(source.pageCount)쪽")
    }

    /// 첫 쪽의 글. 물을 때 읽는다.
    override func accessibilityValue() -> Any? { source.text(0) }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func setFrameSize(_ size: NSSize) {
        let isWidthChanged = size.width != frame.width
        super.setFrameSize(size)
        if isWidthChanged { arrange() }
    }

    /// 가장 넓은 쪽이 창에 꼭 맞는다.
    private func arrange() {
        let sizes = (0..<source.pageCount).map(source.size)
        let scale = max(bounds.width - Self.gap * 2, 1) / max(sizes.map(\.width).max() ?? 1, 1)
        var top = Self.gap
        frames = sizes.map { size in
            let own = CGSize(width: size.width * scale, height: size.height * scale)
            defer { top += own.height + Self.gap }
            return CGRect(x: (bounds.width - own.width) / 2, y: top, width: own.width, height: own.height)
        }
        super.setFrameSize(NSSize(width: frame.width, height: top))
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        for (page, frame) in frames.enumerated() where frame.intersects(dirtyRect) {
            context.saveGState()
            context.clip(to: frame)
            context.translateBy(x: frame.minX, y: frame.minY)
            let scale = frame.width / max(source.size(page).width, 1)
            context.scaleBy(x: scale, y: scale)
            source.draw(page, in: context)
            context.restoreGState()
        }
    }
}
