import AppKit
import DesignSystem
import DoocomKit

/// 새 문서 카드의 한 줄. 빈 종이 둘과 템플릿의 실제 첫 쪽이다. 좁으면 템플릿부터 뺀다.
@MainActor
final class NewTiles: NSView {
    static let height: CGFloat = 108
    private static let (least, most): (CGFloat, CGFloat) = (100, 148)
    private var tiles: [Tile] = []
    var onNew: (NewPaper) -> Void = { _ in }
    var onTemplate: (Template) -> Void = { _ in }

    init() {
        super.init(frame: .zero)
        for paper in NewPaper.allCases { tiles.append(Tile(paper.name, isWide: paper == .landscape) { [weak self] in self?.onNew(paper) }) }
        for own in Template.all { tiles.append(Tile(own.name, template: own) { [weak self] in self?.onTemplate(own) }) }
        tiles.forEach(addSubview)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("새 문서")
        TemplatePictures.loadAll { [weak self] in self?.tiles.forEach { $0.needsDisplay = true } }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    /// 최근 문서가 없을 때 글쇠를 받을 곳
    var first: NSView { tiles[0] }

    override func layout() {
        super.layout()
        let count = max(1, min(tiles.count, Int((bounds.width + Space.medium) / (Self.least + Space.medium))))
        let width = min(Self.most, ((bounds.width - CGFloat(count - 1) * Space.medium) / CGFloat(count)).rounded(.down))
        for (index, tile) in tiles.enumerated() {
            tile.isHidden = index >= count
            tile.frame = CGRect(x: CGFloat(index) * (width + Space.medium), y: 0, width: width, height: Self.height)
        }
    }

    /// 화살표로 옆 카드에 간다.
    fileprivate func step(from tile: Tile, by step: Int) {
        guard let index = tiles.firstIndex(of: tile), tiles.indices.contains(index + step), !tiles[index + step].isHidden else { return }
        window?.makeFirstResponder(tiles[index + step])
    }
}

/// 새 문서 하나. 종이의 그림과 그 아래의 이름이다.
@MainActor
private final class Tile: NSButton {
    private let template: Template?
    private let isWide: Bool
    private let act: () -> Void

    init(_ name: String, isWide: Bool = false, template: Template? = nil, act: @escaping () -> Void) {
        (self.isWide, self.template, self.act) = (isWide, template, act)
        super.init(frame: .zero)
        title = name
        isBordered = false
        focusRingType = .exterior
        target = self
        action = #selector(pressed)
        toolTip = template?.about
        setAccessibilityHelp(template?.about)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: 100, height: NewTiles.height) }
    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { !isHiddenOrHasHiddenAncestor }

    override func keyDown(with event: NSEvent) {
        switch event.keyCode {
        case 0x7B: (superview as? NewTiles)?.step(from: self, by: -1)
        case 0x7C: (superview as? NewTiles)?.step(from: self, by: 1)
        case 0x24, 0x4C: performClick(nil)
        default: super.keyDown(with: event)
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control)
        (isHighlighted ? Palette.pressed : Palette.hover).setFill()
        shape.fill()
        let size = isWide ? CGSize(width: 68, height: 48) : CGSize(width: 48, height: 68)
        let page = CGRect(x: (bounds.midX - size.width / 2).rounded(), y: (44 - size.height / 2).rounded(), width: size.width, height: size.height)
        NSColor.white.setFill()
        page.fill()
        if let own = template.flatMap({ TemplatePictures.known[$0.key] }) { own.draw(in: page, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: [.interpolation: NSImageInterpolation.high.rawValue]) }
        Palette.fieldBorder.setStroke()
        NSBezierPath(rect: page.insetBy(dx: 0.5, dy: 0.5)).stroke()
        let style = NSMutableParagraphStyle()
        (style.alignment, style.lineBreakMode) = (.center, .byTruncatingTail)
        NSAttributedString(string: title, attributes: [.font: Typeface.body, .foregroundColor: Palette.text, .paragraphStyle: style]).draw(in: CGRect(x: Space.tiny, y: bounds.maxY - 24, width: bounds.width - Space.small, height: 16))
    }

    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    override var focusRingMaskBounds: NSRect { bounds }
}
