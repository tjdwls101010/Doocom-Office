import AppKit
import DesignSystem

/// AI가 보낸 추론. 온 그대로 보이고, 오지 않으면 펼치는 단추도 없다. 높이에 한계를 두고 그 안에서 굴린다.
@MainActor
final class ThoughtView: NSView {
    /// 이보다 길면 안에서 굴린다. 답이 화면 밖으로 밀리지 않는 높이다.
    private static let tallest: CGFloat = 168
    private static let indent: CGFloat = 12

    private let scroll = InnerScroll()
    private let text: NSTextView
    private lazy var height = heightAnchor.constraint(equalToConstant: 0)
    private var laidOut: CGFloat = 0
    private(set) var source = ""
    /// 아직 오는 중인가. 다 온 것을 펼치면 첫머리부터 보인다.
    var isLive = false

    init() {
        text = NSTextView(frame: .zero)
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        (text.isEditable, text.isSelectable, text.drawsBackground, text.textContainerInset) = (false, true, false, .zero)
        (text.isVerticallyResizable, text.isHorizontallyResizable) = (false, false)
        text.textContainer?.lineFragmentPadding = 0
        text.textContainer?.widthTracksTextView = false
        text.setAccessibilityLabel("추론")
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (text, true, false, true)
        addSubview(scroll)
        height.isActive = true
        isHidden = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    /// 새 글이 이어 오면 끝을 보고 있을 때만 따라간다. 위를 읽는 중이면 그대로 둔다. 접혀 있는 동안에는 받아 두기만 한다: 조각마다 전체를 배치하면 긴 추론에서 화면이 멈칫한다.
    func show(_ own: String) {
        source = own
        if !isHidden { fill() }
    }

    override var isHidden: Bool { didSet { if !isHidden { fill() } } }

    private static let attributes: [NSAttributedString.Key: Any] = {
        let style = NSMutableParagraphStyle()
        (style.lineSpacing, style.paragraphSpacing, style.lineBreakStrategy) = (3, 4, .hangulWordPriority)
        return [.font: Typeface.body, .foregroundColor: Palette.secondaryText, .paragraphStyle: style]
    }()

    /// 더 온 것만 잇는다. 고른 글이 풀리지 않고, 앞의 글을 다시 배치하지 않는다.
    private func fill() {
        guard let storage = text.textStorage, storage.string != source else { return }
        let follows = isLive && isAtEnd
        let own = source as NSString
        if own.hasPrefix(storage.string) { storage.append(NSAttributedString(string: own.substring(from: storage.length), attributes: Self.attributes)) } else { storage.setAttributedString(NSAttributedString(string: source, attributes: Self.attributes)) }
        measure()
        if follows { scrollToEnd() }
    }

    private var isAtEnd: Bool { scroll.contentView.bounds.maxY >= text.frame.height - 6 }
    private func scrollToEnd() { text.scroll(NSPoint(x: 0, y: max(0, text.frame.height - scroll.contentView.bounds.height))) }

    /// 글의 폭은 막대가 있든 없든 같다. 막대가 생길 때마다 폭이 달라지면 높이와 막대가 서로를 바꾸며 배치가 끝나지 않는다.
    private func measure() {
        let bar = NSScroller.scrollerWidth(for: .regular, scrollerStyle: .legacy)
        let width = max(40, bounds.width - Self.indent - bar)
        guard let container = text.textContainer, let manager = text.layoutManager else { return }
        container.containerSize = CGSize(width: width, height: .greatestFiniteMagnitude)
        manager.ensureLayout(for: container)
        let whole = manager.usedRect(for: container).height.rounded(.up)
        text.setFrameSize(NSSize(width: width, height: whole))
        let shown = min(whole, Self.tallest)
        if height.constant != shown { height.constant = shown }
        scroll.frame = CGRect(x: Self.indent, y: 0, width: bounds.width - Self.indent, height: shown)
        laidOut = bounds.width
    }

    override func layout() {
        super.layout()
        if laidOut != bounds.width { measure() }
    }

    override func draw(_ dirtyRect: NSRect) {
        Palette.hairline.setFill()
        NSBezierPath(roundedRect: CGRect(x: 1, y: 1, width: 2, height: bounds.height - 2), xRadius: 1, yRadius: 1).fill()
    }

    /// 펼치고 접는 단추. 일하는 동안과 끝난 뒤의 두 자리에 있다.
    static func button(_ act: @escaping @MainActor () -> Void) -> ToolButton {
        let own = ToolButton("추론 보기", icon: nil, look: .menu) { _ in act() }
        (own.opensMenu, own.opensOnPress, own.takesFocus) = (true, false, true)
        // 단추에서 화면을 읽어 주는 기능이 보는 것은 셀이다. 접힌 것도 말해야 펼칠 수 있음을 안다.
        own.cell?.setAccessibilityExpanded(false)
        return own
    }
}

/// 다른 굴리는 화면 안에 든 것. 끝까지 굴렸으면 바깥이 이어서 굴러간다.
private final class InnerScroll: NSScrollView {
    override func scrollWheel(with event: NSEvent) {
        let (shown, whole) = (contentView.bounds, documentView?.frame.height ?? 0)
        let isAtEdge = event.scrollingDeltaY > 0 ? shown.minY <= 0 : shown.maxY >= whole - 1
        if whole <= shown.height + 1 || isAtEdge { nextResponder?.scrollWheel(with: event) } else { super.scrollWheel(with: event) }
    }
}
