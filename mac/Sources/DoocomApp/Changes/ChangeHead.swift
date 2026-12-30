import AppKit
import DesignSystem

/// 바뀐 곳 하나의 머리줄: 번호와 자리('1쪽 · 추진 배경'). 고른 곳의 번호에만 종이의 것과 같은 동그라미를 씌운다. 다 씌우면 어디를 보고 있는지 말하지 못한다.
@MainActor
final class ChangeHead: NSView {
    static let height: CGFloat = 18
    private let (number, place, isOpen): (Int, String, Bool)

    init(_ number: Int, _ place: String, isOpen: Bool) {
        (self.number, self.place, self.isOpen) = (number, place, isOpen)
        super.init(frame: .zero)
        heightAnchor.constraint(equalToConstant: Self.height).isActive = true
        setAccessibilityElement(false)
        toolTip = place.isEmpty ? nil : place
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        let digits = NSAttributedString(string: "\(number)", attributes: [.font: Typeface.digits, .foregroundColor: Palette.secondaryText])
        // 두 자리까지는 자리의 말이 같은 데서 시작한다.
        let box = CGRect(x: 0, y: 0, width: max(Self.height, digits.size().width.rounded(.up) + 6), height: Self.height)
        if isOpen {
            Badge.draw(number, in: box.insetBy(dx: 0, dy: 0.5), fill: Palette.text, ink: Palette.onText)
        } else {
            digits.draw(at: CGPoint(x: box.midX - digits.size().width / 2, y: (box.height - digits.size().height) / 2))
        }
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        let own = NSAttributedString(string: place, attributes: [.font: Typeface.label, .foregroundColor: Palette.secondaryText, .paragraphStyle: style])
        own.draw(with: CGRect(x: box.maxX + 5, y: (box.height - own.size().height) / 2, width: max(0, bounds.width - box.maxX - 5), height: own.size().height), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
    }
}
