import AppKit

/// 창의 바닥. 리퀴드에서는 바탕화면이 비치는 유리와 그 위에 덮는 색이고, 솔리드에서는 아무것도 없이 창의 바탕색이 보인다.
///
/// 유리의 자식은 앞뒤가 지켜진다는 보장이 없어, 창틀은 유리 안이 아니라 이 뷰의 위에 평범한 형제로 놓인다.
@MainActor
public final class Backdrop: NSView {
    private let solid: NSColor
    private var glass: NSView?
    private let cover = Cover()

    /// `solid`는 솔리드에서의 바탕색이다.
    public init(solid: NSColor) {
        self.solid = solid
        super.init(frame: .zero)
        autoresizingMask = [.width, .height]
        cover.autoresizingMask = [.width, .height]
        setAccessibilityElement(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// `view`의 맨 밑에 깐다.
    public func lay(under view: NSView) {
        frame = view.bounds
        view.addSubview(self, positioned: .below, relativeTo: nil)
    }

    public override func hitTest(_ point: NSPoint) -> NSView? { nil }

    /// 내용을 창에 단 다음에 부른다. 다는 도중에 창의 바탕을 바꾸면 AppKit이 내용을 제목 막대의 앞에 놓아, 제목 막대가 가려지고 눌리지 않는다.
    public static func dress(_ window: NSWindow) { window.contentView?.subviews.lazy.compactMap { $0 as? Backdrop }.first?.dress() }

    /// 지금 모습에 맞춘다.
    private func dress() {
        guard let window else { return }
        guard Look.now.cover != nil, #available(macOS 26, *) else {
            subviews.forEach { $0.removeFromSuperview() }
            glass = nil
            (window.isOpaque, window.backgroundColor) = (true, solid)
            return
        }
        (window.isOpaque, window.backgroundColor) = (false, .clear)
        if glass == nil {
            let own = NSGlassEffectView(frame: bounds)
            (own.cornerRadius, own.contentView, own.autoresizingMask) = (0, NSView(), [.width, .height])
            glass = own
            cover.frame = bounds
            [own, cover].forEach(addSubview)
        }
        cover.needsDisplay = true
    }
}

private final class Cover: NSView {
    override func draw(_ dirtyRect: NSRect) {
        Palette.chrome.withAlphaComponent(Look.now.cover ?? 0).setFill()
        dirtyRect.fill()
    }
}
