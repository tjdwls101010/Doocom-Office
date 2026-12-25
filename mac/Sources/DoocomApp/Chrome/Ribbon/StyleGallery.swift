import AppKit
import DesignSystem
import DoocomKit

/// 스타일을 그 모양대로 보여 주고 눌러서 입힌다.
@MainActor
final class StyleGallery: NSView {
    private static let chip = CGSize(width: 78, height: 52)
    private let count: Int
    private let host: CommandHost
    private var state = DocumentState()

    init(count: Int, controls: ControlSet, host: CommandHost) {
        (self.count, self.host) = (count, host)
        super.init(frame: .zero)
        controls.follow { [weak self] in self?.show($0) }
        toolTip = "스타일"
        setAccessibilityElement(true)
        setAccessibilityRole(.list)
        setAccessibilityLabel("스타일")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: CGFloat(count) * (Self.chip.width + 4) + 20, height: Self.chip.height) }

    private func show(_ state: DocumentState) {
        alphaValue = state.engine.editable ? 1 : 0.4
        guard state.styles != self.state.styles || state.style != self.state.style else { return }
        self.state = state
        needsDisplay = true
    }

    /// 지금 스타일이 언제나 보이게 한다.
    private var shown: [StyleInfo] {
        let all = state.styles.filter { $0.kind == "paragraph" }
        var first = Array(all.prefix(count))
        if let current = all.first(where: { $0.name == state.style }), !first.contains(current), !first.isEmpty { first[first.count - 1] = current }
        return first
    }

    private func frame(_ index: Int) -> CGRect { CGRect(origin: NSPoint(x: CGFloat(index) * (Self.chip.width + 4), y: 0), size: Self.chip) }
    private var more: CGRect { CGRect(x: bounds.maxX - 18, y: 0, width: 18, height: bounds.height) }

    override func draw(_ dirtyRect: NSRect) {
        for (index, info) in shown.enumerated() {
            let rect = frame(index)
            let on = info.name == state.style
            let shape = NSBezierPath(roundedRect: rect.insetBy(dx: 1, dy: 1), xRadius: Radius.control, yRadius: Radius.control)
            Palette.field.setFill()
            shape.fill()
            (on ? Palette.accent : Palette.hairline).setStroke()
            shape.lineWidth = on ? 1.5 : 1
            shape.stroke()
            NSGraphicsContext.saveGraphicsState()
            shape.addClip()
            draw(info, in: rect)
            NSGraphicsContext.restoreGraphicsState()
        }
        Chevron.draw(at: NSPoint(x: more.midX, y: more.midY), color: Palette.secondaryText)
    }

    private func draw(_ info: StyleInfo, in rect: CGRect) {
        // 큰 제목 스타일도 칸 안에 들어가되, 서로의 크기 차이는 보이게 한다.
        let size = min(max(info.points * 1.05, 10), 17)
        let base = NSFontManager.shared.font(withFamily: info.font ?? "", traits: info.bold ? .boldFontMask : [], weight: 5, size: size) ?? .systemFont(ofSize: size, weight: info.bold ? .bold : .regular)
        // 검은 글씨는 어두운 화면에서 보이지 않으므로 화면의 글자색을 따른다.
        let color = info.color == "#000000" ? Palette.text : NSColor(hex: info.color) ?? Palette.text
        let sample = NSAttributedString(string: "가나다", attributes: [.font: base, .foregroundColor: color])
        let box = sample.size()
        sample.draw(at: NSPoint(x: rect.midX - box.width / 2, y: rect.minY + 18 - box.height / 2))
        let style = NSMutableParagraphStyle()
        (style.alignment, style.lineBreakMode) = (.center, .byTruncatingTail)
        (info.name as NSString).draw(in: CGRect(x: rect.minX + 4, y: rect.maxY - 18, width: rect.width - 8, height: 14), withAttributes: [.font: Typeface.caption, .foregroundColor: Palette.secondaryText, .paragraphStyle: style])
    }

    override func mouseDown(with event: NSEvent) {
        guard host.state.engine.editable else { return NSSound.beep() }
        let point = convert(event.locationInWindow, from: nil)
        if more.contains(point) { return openAll() }
        if let index = shown.indices.first(where: { frame($0).contains(point) }) { apply(shown[index].name) }
    }

    private func apply(_ name: String) { host.run(EngineCall(.styleApply, with: ["style": .string(name)])) }

    private func openAll() {
        let menu = NSMenu()
        for info in state.styles {
            let item = NSMenuItem(title: info.name, action: #selector(pick(_:)), keyEquivalent: "")
            item.target = self
            item.state = info.name == state.style ? .on : .off
            menu.addItem(item)
        }
        menu.addItem(.separator())
        menu.addItem(MainMenu.item(CommandTable["style.dialog"], keymap: host.keymap))
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: bounds.maxY + 4), in: self)
    }

    @objc private func pick(_ item: NSMenuItem) { apply(item.title) }

    override func accessibilityChildren() -> [Any]? {
        shown.enumerated().map { index, info in
            let element = StyleElement()
            element.setAccessibilityParent(self)
            element.setAccessibilityRole(.button)
            element.setAccessibilityLabel(info.name)
            element.setAccessibilitySelected(info.name == state.style)
            element.setAccessibilityFrameInParentSpace(CGRect(x: frame(index).minX, y: bounds.height - frame(index).maxY, width: Self.chip.width, height: Self.chip.height))
            let editable = host.state.engine.editable
            element.setAccessibilityEnabled(editable)
            element.setAccessibilityHelp(editable ? nil : Need.readOnly)
            if editable { element.press = { [weak self] in self?.apply(info.name) } }
            return element
        }
    }
}

private final class StyleElement: NSAccessibilityElement {
    /// 꺼져 있으면 `nil`이다.
    var press: (() -> Void)?
    override func accessibilityPerformPress() -> Bool { press?(); return press != nil }
}

extension StyleInfo {
    var points: Double { JSONValue.string(size).length(in: .point) ?? 10 }
}
