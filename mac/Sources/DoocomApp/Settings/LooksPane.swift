import AppKit
import DesignSystem

/// 설정의 '모습': 창틀의 모습과 비침, 화면 구성
@MainActor
final class LooksPane: NSView {
    private let preferences: Preferences
    private let grid: PickGrid
    private let slider = NSSlider(value: 0, minValue: 0, maxValue: 1, target: nil, action: nil)
    private let reason = Label("", Typeface.label, Palette.secondaryText)
    private let ends = [Label("은은하게", Typeface.label, Palette.secondaryText), Label("투명하게", Typeface.label, Palette.secondaryText)]

    init(preferences: Preferences) {
        self.preferences = preferences
        grid = Self.cards { style in preferences.look = Look.Choice(style, cover: preferences.look?.cover ?? Look.usualCover) }
        super.init(frame: .zero)
        (slider.target, slider.action, slider.isContinuous) = (self, #selector(slid), true)
        slider.setAccessibilityLabel("비침")
        slider.widthAnchor.constraint(equalToConstant: 200).isActive = true
        let layouts = PickGrid("화면 구성", columns: 2, cell: Self.card, gap: Space.large, [
            .init(value: ChromeLayout.ribbon.rawValue, name: "리본") { LayoutPicture.draw(.ribbon, in: $0, $1) }, .init(value: ChromeLayout.compact.rawValue, name: "간결") { LayoutPicture.draw(.compact, in: $0, $1) },
        ]) { value in ChromeLayout(rawValue: value).map { preferences.view.layout = $0 } }
        layouts.show(preferences.view.layout.rawValue)
        let ruler = CheckBox("눈금자 보이기") { preferences.view.ruler = $0 }
        ruler.show(preferences.view.ruler)
        let lineNumbers = CheckBox("줄 번호 보이기") { preferences.view.lineNumbers = $0 }
        lineNumbers.show(preferences.view.lineNumbers)
        let clearness = row([Label("비침", Typeface.body, Palette.secondaryText), ends[0], slider, ends[1]])
        let stack = column([
            Label("창틀", Typeface.strong), grid, clearness, reason, Label("화면 구성", Typeface.strong), layouts,
            Label("리본은 기능을 늘 펼쳐 두고, 간결은 오른쪽 속성 패널과 ⌘K로 씁니다.", Typeface.label, Palette.secondaryText), row([ruler, lineNumbers], spacing: Space.huge),
            Label("새로 여는 윈도우부터 적용됩니다. 열려 있는 윈도우는 보기 메뉴에서 변경하세요.", Typeface.label, Palette.secondaryText),
        ])
        stack.setCustomSpacing(Space.huge, after: reason)
        stack.pin(to: self, insets: NSEdgeInsets())
        NotificationCenter.default.addObserver(self, selector: #selector(follow), name: Preferences.changed, object: preferences)
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(follow), name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
        follow()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private static let card = CGSize(width: 246, height: 148)

    /// 창틀의 모습을 고르는 카드 두 장. 쓸 수 없는 macOS에서는 리퀴드가 꺼져 있다.
    static func cards(width: CGFloat = card.width, _ pick: @escaping @MainActor (Look.Style) -> Void) -> PickGrid {
        PickGrid("창틀의 외관", columns: 2, cell: CGSize(width: width, height: card.height), gap: Space.large, Look.Style.allCases.map { style in
            .init(value: style.rawValue, name: LayoutPicture.spoken(style), unavailable: style == .liquid && Look.obstacle() == .oldSystem ? Look.Obstacle.oldSystem.told : nil) { LayoutPicture.draw(style, in: $0, $1) }
        }) { Look.Style(rawValue: $0).map(pick) }
    }

    @objc private func slid() { preferences.look = Look.Choice(.liquid, cover: (1 - slider.doubleValue) * Look.mostCover) }

    /// 고른 것과, 그대로 보이지 않으면 그 까닭
    @objc private func follow() {
        let (choice, obstacle) = (preferences.shownLook, Look.obstacle())
        grid.show(choice.style.rawValue)
        slider.isEnabled = choice.style == .liquid && obstacle == nil
        ends.forEach { $0.textColor = slider.isEnabled ? Palette.secondaryText : Palette.disabledText }
        slider.doubleValue = 1 - choice.cover / Look.mostCover
        slider.setAccessibilityValueDescription("\(Int((slider.doubleValue * 100).rounded()))%")
        reason.stringValue = obstacle == .oldSystem || choice.style == .liquid ? obstacle?.told ?? "창틀에 바탕화면이 비칩니다. 종이와 대화상자는 그대로입니다." : "창틀이 한 가지 색입니다."
    }
}

/// 처음 켠 사람이 모습을 고르는 카드. 리퀴드로 시작하고, 그대로 쓰는 것까지 한 번 고를 때까지 첫 화면에 남는다.
@MainActor
final class LookCards: NSView {
    static func needed(_ preferences: Preferences) -> Bool { preferences.look == nil && Look.obstacle() == nil }

    private let preferences: Preferences
    private let grid: PickGrid
    private let note = Label("", Typeface.label, Palette.secondaryText)

    init(_ preferences: Preferences) {
        self.preferences = preferences
        // 첫 화면의 오른쪽 폭(495)에 두 장이 들어간다. 설정에서 이미 고른 비침이 있으면 그대로 둔다.
        grid = LooksPane.cards(width: 239) { preferences.look = Look.Choice($0, cover: preferences.look?.cover ?? Look.usualCover) }
        super.init(frame: .zero)
        NotificationCenter.default.addObserver(self, selector: #selector(follow), name: Preferences.changed, object: preferences)
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(follow), name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
        grid.onPreview = { [weak self] name in
            let passing = name.flatMap(Look.Style.init)
            Look.wear(passing.map { Look.Choice($0, cover: preferences.look?.cover ?? Look.usualCover) } ?? preferences.shownLook)
            self?.tell(passing)
        }
        column([Label("외관을 선택하세요", Typeface.title), grid, note], spacing: Space.medium).pin(to: self, insets: NSEdgeInsets())
        grid.show(preferences.shownLook.style.rawValue)
        tell(nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func follow() {
        grid.show(preferences.shownLook.style.rawValue)
        let old = note.stringValue
        tell(nil)
        // 이미 골라진 카드를 누르면 화면이 그대로라 말로만 알 수 있다.
        if note.stringValue != old { Announcer.say(note.stringValue, from: self) }
    }

    private func tell(_ passing: Look.Style?) {
        let shown = LayoutPicture.name(preferences.shownLook.style)
        note.stringValue = if let obstacle = Look.obstacle() { obstacle.told }
        else if let passing { "\(LayoutPicture.name(passing))를 미리 보고 있습니다. Return을 누르면 정해집니다." }
        else if preferences.look == nil { "지금은 \(shown)입니다. 그대로 쓰려면 한 번 누르세요." }
        else { "\(shown)로 정했습니다. 설정의 ‘외관’에서 언제든 바꿀 수 있습니다." }
    }
}

extension LayoutPicture {
    static func name(_ style: Look.Style) -> String { style == .solid ? "솔리드" : "리퀴드" }
    static func spoken(_ style: Look.Style) -> String { style == .solid ? "솔리드, 창틀이 한 가지 색" : "리퀴드, 바탕화면이 비침" }

    /// 바탕화면 위에 놓인 작은 창. 리퀴드는 창틀에 바탕화면이 비친다.
    static func draw(_ style: Look.Style, in rect: CGRect, _ color: NSColor) {
        let desktop = CGRect(x: rect.minX + 28, y: rect.minY + 14, width: rect.width - 56, height: 98)
        let shape = NSBezierPath(roundedRect: desktop, xRadius: Radius.inner, yRadius: Radius.inner)
        NSGraphicsContext.saveGraphicsState()
        shape.addClip()
        wallpaper?.draw(in: desktop, angle: 35)
        let window = CGRect(x: desktop.minX + 22, y: desktop.minY + 14, width: desktop.width - 44, height: desktop.height)
        let frame = NSBezierPath(roundedRect: window, xRadius: Radius.control, yRadius: Radius.control)
        Palette.chrome.withAlphaComponent(style == .solid ? 1 : 0.38).setFill()
        frame.fill()
        frame.addClip()
        let (side, head) = (CGFloat(28), CGFloat(24))
        Palette.desk.setFill()
        CGRect(x: window.minX + side, y: window.minY + head, width: window.width, height: window.height).fill()
        NSColor.white.setFill()
        let page = CGRect(x: window.minX + side + 22, y: window.minY + head + 8, width: 62, height: 80)
        page.fill()
        NSColor(white: 0.72, alpha: 1).setFill()
        for row in 0..<7 { CGRect(x: page.minX + 8, y: page.minY + 9 + CGFloat(row) * 7, width: row % 4 == 3 ? 28 : 46, height: 2).fill() }
        Palette.text.withAlphaComponent(0.55).setFill()
        for column in 0..<11 { NSBezierPath(roundedRect: CGRect(x: window.minX + 9 + CGFloat(column) * 12.5, y: window.minY + 12, width: 8, height: 5), xRadius: 1.5, yRadius: 1.5).fill() }
        for row in 0..<4 { CGRect(x: window.minX + 6, y: window.minY + head + 9 + CGFloat(row) * 9, width: row % 2 == 0 ? 17 : 12, height: 2.5).fill() }
        NSGraphicsContext.restoreGraphicsState()
        Palette.fieldBorder.setStroke()
        shape.stroke()
        let label = NSAttributedString(string: name(style), attributes: [.font: Typeface.strong, .foregroundColor: color])
        label.draw(at: NSPoint(x: rect.midX - label.size().width / 2, y: rect.maxY - 27))
    }

    /// 어떤 바탕화면에서나 비침을 알아볼 수 있게 색이 뚜렷이 바뀌는 그림을 쓴다.
    private static let wallpaper = NSGradient(colors: [NSColor(srgbRed: 0.98, green: 0.62, blue: 0.45, alpha: 1), NSColor(srgbRed: 0.72, green: 0.45, blue: 0.86, alpha: 1), NSColor(srgbRed: 0.25, green: 0.52, blue: 0.92, alpha: 1)])
}
