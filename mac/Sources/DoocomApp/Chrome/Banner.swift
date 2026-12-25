import AppKit
import DesignSystem

/// 내용을 잃을 수 있다는 경고. 상태줄의 말은 다음 일이 지우므로, 놓치면 안 되는 것은 까닭이 풀리거나 사람이 닫을 때까지 본문 위에 남긴다.
enum Warning: Int, CaseIterable {
    /// 갑자기 끝나면 되살릴 것이 없다.
    case noRecoveryCopy
    /// 되살렸지만 다 담겨 있지 않았다. 원본에는 남아 있을 수 있어, 그대로 저장하라고 권하지 않는다.
    case recoveredWithLoss

    var remedy: String {
        switch self {
        case .noRecoveryCopy: "지금 저장"
        case .recoveredWithLoss: "다른 이름으로 저장…"
        }
    }
}

/// 본문 위의 띠. 경고가 여럿이면 하나씩 보이고, 닫으면 다음 것이 나온다.
@MainActor
final class Banner: Surface {
    private(set) var texts: [Warning: String] = [:]
    private let label = Label("", Typeface.body, Palette.text, wraps: true)
    private let icon = NSImageView()
    private lazy var save = PushButton(Warning.noRecoveryCopy.remedy) { [weak self] in if let shown = self?.shown { self?.onSave(shown.warning) } }
    private lazy var close = ToolButton("경고 닫기", icon: .symbol("xmark")) { [weak self] _ in self?.dismiss() }
    var onSave: (Warning) -> Void = { _ in }
    /// 사람이 닫았다.
    var onClose: () -> Void = {}
    /// 보이는 높이가 바뀌었다.
    var onResize: () -> Void = {}
    private static let margin = NSEdgeInsets(top: 6, left: 14, bottom: 7, right: 8)

    var shown: (warning: Warning, text: String)? { Warning.allCases.first { texts[$0] != nil }.map { ($0, texts[$0] ?? "") } }

    init() {
        super.init(Palette.panel)
        close.toolTip = close.title
        close.takesFocus = true
        // 목록이 길어도 본문을 덮지 않는다. 다 보이지 못한 글은 도움말로 보인다.
        label.maximumNumberOfLines = 3
        label.cell?.truncatesLastVisibleLine = true
        icon.image = Icon.symbol("exclamationmark.triangle.fill").image(points: 13)
        icon.contentTintColor = Palette.danger
        for view in [icon, label, save, close] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = true
            addSubview(view)
        }
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("경고")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// `text`가 없으면 그 경고를 거둔다.
    func show(_ warning: Warning, _ text: String?) {
        let before = shown?.text
        texts[warning] = text
        label.stringValue = shown?.text ?? ""
        label.toolTip = shown?.text
        if let shown, save.title != shown.warning.remedy {
            save.title = shown.warning.remedy
            save.invalidateIntrinsicContentSize()
        }
        needsLayout = true
        onResize()
        // 하나를 닫아 다음 것이 나왔을 때도 읽어 준다.
        guard let now = shown?.text, now != before else { return }
        NSAccessibility.post(element: self, notification: .announcementRequested, userInfo: [.announcement: now, .priority: NSAccessibilityPriorityLevel.high.rawValue])
    }

    private func dismiss() {
        if let shown { show(shown.warning, nil) }
        onClose()
    }

    private func textSize(_ width: CGFloat) -> CGSize {
        let used = Self.margin.left + 16 + Space.small + Space.medium + save.intrinsicContentSize.width + Space.tiny + close.intrinsicContentSize.width + Self.margin.right
        let room = max(80, width - used)
        return CGSize(width: room, height: label.cell?.cellSize(forBounds: CGRect(x: 0, y: 0, width: room, height: .greatestFiniteMagnitude)).height ?? 0)
    }

    /// 이 폭에서 글이 다 보이는 높이. 보일 것이 없으면 0이다.
    func height(for width: CGFloat) -> CGFloat {
        shown == nil ? 0 : max(save.intrinsicContentSize.height, textSize(width).height.rounded(.up)) + Self.margin.top + Self.margin.bottom
    }

    override func layout() {
        super.layout()
        let text = textSize(bounds.width)
        let middle = (bounds.height - 1) / 2
        func centered(_ x: CGFloat, _ size: CGSize) -> CGRect { CGRect(x: x, y: (middle - size.height / 2).rounded(), width: size.width, height: size.height) }
        icon.frame = centered(Self.margin.left, CGSize(width: 16, height: 16))
        label.frame = centered(icon.frame.maxX + Space.small, CGSize(width: text.width, height: text.height.rounded(.up)))
        close.frame = centered(bounds.width - Self.margin.right - close.intrinsicContentSize.width, close.intrinsicContentSize)
        save.frame = centered(close.frame.minX - Space.tiny - save.intrinsicContentSize.width, save.intrinsicContentSize)
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        Palette.hairline.setFill()
        CGRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1).fill()
    }
}
