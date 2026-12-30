import AppKit
import DesignSystem
import DoocomKit

/// 비교하는 동안 본문 위에 있는 얇은 띠: 무엇과 견주는지, 몇 곳이 바뀌었는지, 앞뒤로 가기와 끝내기
@MainActor
final class CompareBar: Surface {
    static let height: CGFloat = 39
    private let label = Label("", Typeface.body, Palette.text)
    private let count = Label("", Typeface.body, Palette.secondaryText)
    private lazy var back = ToolButton("이전 바뀐 곳", icon: .symbol("chevron.up")) { [weak self] _ in self?.onGo(-1) }
    private lazy var next = ToolButton("다음 바뀐 곳", icon: .symbol("chevron.down")) { [weak self] _ in self?.onGo(1) }
    private lazy var end = PushButton("비교 끝내기") { [weak self] in self?.onEnd() }
    var onGo: (Int) -> Void = { _ in }
    var onEnd: () -> Void = {}
    /// 보이거나 숨었다.
    var onResize: () -> Void = {}
    private(set) var isOn = false
    /// 띠에 적힌 말. 화면을 읽어 주는 기능도 이것을 읽는다.
    var told: String { "\(label.stringValue) · \(count.stringValue)" }

    init() {
        super.init(Palette.panel)
        for own in [back, next] { (own.toolTip, own.takesFocus) = (own.title, true) }
        label.lineBreakMode = .byTruncatingMiddle
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        count.setContentCompressionResistancePriority(.defaultHigh, for: .horizontal)
        // 띠의 높이까지 늘어나지 않는다.
        end.setContentHuggingPriority(.required, for: .vertical)
        let line = row([label, count, spacer(), back, next, end])
        line.setCustomSpacing(0, after: back)
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.medium, bottom: 1, right: Space.small)
        line.pin(to: self)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("비교")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// `name`과 견준다. 없으면 띠를 거둔다. 아직 세지 못했으면 `found`가 없다. `opened`는 목록에서 고른 곳이다.
    func show(_ name: String?, _ found: Comparison?, opened: UInt64? = nil) {
        let spots = found?.spots.count
        label.stringValue = name.map { Wording.with("과", "와", after: $0) + " 비교" } ?? ""
        label.toolTip = label.stringValue
        count.stringValue = found.map { Self.told($0, opened) } ?? ""
        for own in [back, next] { own.isEnabled = (spots ?? 0) > 0 }
        guard isOn != (name != nil) else { return }
        isOn = name != nil
        onResize()
    }

    /// '바뀐 곳 12', 고른 곳이 있으면 '바뀐 곳 3 / 12'
    private static func told(_ own: Comparison, _ opened: UInt64?) -> String {
        if own.isUnrelated { return "거의 모두 다릅니다" }
        if own.spots.isEmpty { return "바뀐 곳이 없습니다" }
        let at = opened.flatMap { id in own.spots.firstIndex { $0.id == id } }
        return "바뀐 곳 " + (at.map { "\(($0 + 1).formatted()) / " } ?? "") + own.spots.count.formatted()
    }

    override func cancelOperation(_ sender: Any?) { onEnd() }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        Palette.hairline.setFill()
        CGRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1).fill()
    }
}
