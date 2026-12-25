import AppKit
import DesignSystem

/// 아래의 상태줄: 쪽·구역·줄·칸·글자 수, 알릴 말, 확대
@MainActor
final class StatusBarView: Surface {
    static let height: CGFloat = 26

    /// 폭이 모자라면 뒤의 것부터 숨긴다.
    enum Item: Int, CaseIterable {
        case page, characters, place

        /// 누르면 할 일과 그 도움말
        var command: CommandID? { switch self { case .page: "edit.go-to"; case .characters: "file.information"; case .place: nil } }
        var help: String? { switch self { case .page: "다른 쪽으로 가기"; case .characters: "문서 정보와 통계 보기"; case .place: nil } }
    }
    /// 보이는 것들의 자리. 누를 곳과 도움말과 화면을 읽어 주는 기능이 함께 쓴다.
    private var places: [(item: Item, rect: CGRect)] = []
    private var pressed: Item?
    private var elements: [StatusItem] = []
    private let host: CommandHost
    private var state = DocumentState()
    private(set) var message: (text: String, isUrgent: Bool)?
    private let slider = NSSlider()
    private let minus: ToolButton
    private let plus: ToolButton
    private let percent: ToolButton
    /// 이 Mac에 없는 글꼴이 있을 때만 있다. 단추의 이름은 바꿀 수 없어 수가 바뀌면 새로 만든다.
    private var fonts: ToolButton?
    var fontsPlace: CGRect { fonts?.frame ?? CGRect(x: zoomLeft, y: 0, width: 0, height: bounds.height) }
    /// 확대를 정한다.
    var onZoom: (CGFloat) -> Void = { _ in }

    init(host: CommandHost) {
        self.host = host
        minus = ToolButton("축소", icon: .symbol("minus")) { _ in host.perform("view.zoom.out") }
        plus = ToolButton("확대", icon: .symbol("plus")) { _ in host.perform("view.zoom.in") }
        percent = ToolButton("확대 비율", icon: nil, look: .icon) { button in
            let menu = NSMenu()
            for id in ["view.zoom.actual", "view.zoom.width", "view.zoom.page"] as [CommandID] { menu.addItem(MainMenu.item(CommandTable[id], keymap: host.keymap)) }
            menu.popUp(positioning: nil, at: NSPoint(x: 0, y: -4), in: button)
        }
        super.init(Palette.chrome)
        (slider.controlSize, slider.trackFillColor) = (.mini, Palette.fieldBorder)
        slider.target = self
        slider.action = #selector(slid)
        slider.setAccessibilityLabel("확대")
        slider.refusesFirstResponder = true
        for view in [minus, plus, percent] { view.toolTip = view.title }
        for view in [slider, minus, plus, percent] as [NSView] { addSubview(view) }
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("상태줄")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Self.height) }

    func update(_ state: DocumentState) {
        guard state != self.state else { return }
        self.state = state
        if fonts?.title != fontsTitle { makeFonts() }
        (slider.minValue, slider.maxValue) = (log(state.zoomRange.lowerBound), log(state.zoomRange.upperBound))
        slider.doubleValue = log(state.zoom)
        percent.setAccessibilityValue(zoomText)
        // 막대의 값은 비율의 로그라 그대로 읽으면 뜻이 없다.
        slider.setAccessibilityValueDescription(zoomText)
        setAccessibilityValue(shown.map(text).joined(separator: ", "))
        arrange()
    }

    /// 보이는 것들의 자리를 다시 잡는다.
    private func arrange() {
        var x: CGFloat = 14
        let old = places
        places = shown.map { item in
            defer { x += width(text(item)) + 20 }
            return (item, CGRect(x: x - 6, y: 0, width: width(text(item)) + 12, height: bounds.height))
        }
        if places.map(\.item) != old.map(\.item) || places.map(\.rect) != old.map(\.rect) {
            // 상태줄 전체의 도움말도 함께 지워진다. 아래에서 다시 정한다.
            toolTip = nil
            removeAllToolTips()
            for own in places where own.item.help != nil { addToolTip(own.rect, owner: self, userData: nil) }
            window?.invalidateCursorRects(for: self)
            explainCut()
        }
        needsDisplay = true
    }

    @objc func view(_ view: NSView, stringForToolTip tag: NSView.ToolTipTag, point: NSPoint, userData data: UnsafeMutableRawPointer?) -> String { item(at: point)?.help ?? "" }

    private func item(at point: CGPoint) -> Item? { places.first { $0.rect.contains(point) && $0.item.command != nil }?.item }

    override func mouseDown(with event: NSEvent) {
        pressed = item(at: convert(event.locationInWindow, from: nil))
        needsDisplay = true
    }

    /// 누른 채 벗어나서 놓으면 그만둔다.
    override func mouseUp(with event: NSEvent) {
        let own = pressed
        pressed = nil
        needsDisplay = true
        if let own, item(at: convert(event.locationInWindow, from: nil)) == own { own.command.map(host.perform) }
    }

    override func resetCursorRects() { for own in places where own.item.command != nil { addCursorRect(own.rect, cursor: .pointingHand) } }

    override func accessibilityChildren() -> [Any]? {
        let own = places.filter { $0.item.command != nil }
        elements = own.map { place in StatusItem(label: "\(text(place.item)), \(place.item.help ?? "")", rect: place.rect, in: self) { [host] in place.item.command.map(host.perform) } }
        return elements + (super.accessibilityChildren() ?? [])
    }

    private var fontsTitle: String? { state.missingFonts.isEmpty ? nil : "대체 글꼴 \(state.missingFonts.count)" }

    private func makeFonts() {
        fonts?.removeFromSuperview()
        fonts = fontsTitle.map { title in
            let own = ToolButton(title, icon: nil, look: .menu) { [host] _ in host.perform("tools.missing-fonts") }
            own.toolTip = "이 Mac에 없어 다른 글꼴로 그리는 것들"
            addSubview(own)
            return own
        }
        needsLayout = true
    }

    /// 다음에 문서가 바뀔 때까지 보인다. 화면을 읽어 주는 사람에게도 알린다.
    func say(_ text: String?, isUrgent: Bool = false) {
        guard message?.text != text else { return }
        message = text.map { ($0, isUrgent) }
        explainCut()
        arrange()
        if let text {
            NSAccessibility.post(element: self, notification: .announcementRequested, userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue])
        }
        needsDisplay = true
    }

    @objc private func slid() { onZoom(exp(slider.doubleValue)) }

    private var zoomText: String { "\(Int((state.zoom * 100).rounded()))%" }

    func text(_ item: Item) -> String {
        switch item {
        case .page: "\(state.page) / \(state.engine.pages) 쪽"
        case .characters: "\(state.engine.characters.formatted())자"
        case .place: "\(state.place.section)구역 · \(state.place.line)줄 · \(state.place.column)칸"
        }
    }

    private func width(_ text: String) -> CGFloat { (text as NSString).size(withAttributes: [.font: Typeface.digits]).width.rounded(.up) }

    /// 확대 도구의 왼쪽 끝
    private var zoomLeft: CGFloat { bounds.width - (slider.isHidden ? 104 : 204) }

    /// 알릴 말이 쓸 수 있는 오른쪽 끝
    private var right: CGFloat { zoomLeft - (fonts.map { $0.intrinsicContentSize.width + 8 } ?? 0) }

    private var room: CGFloat { right - 28 }

    /// 자리가 모자라 다 보이지 못하는 알림은 도움말로도 보인다.
    private func explainCut() { toolTip = message.flatMap { width($0.text) > room ? $0.text : nil } }

    private var shown: [Item] {
        let room = self.room - (message.map { width($0.text) + 24 } ?? 0)
        // 모든 쪽 보기에서는 커서가 보이지 않아 줄과 칸을 말할 것이 없다.
        let items = Item.allCases.filter { !state.view.allPages || $0 != .place }
        let groups = items.map { Folding.Group(widths: [width(text($0)) + 20, 0], importance: -$0.rawValue) }
        return zip(items, Folding.levels(groups, in: room)).filter { $1 == 0 }.map(\.0)
    }

    override func layout() {
        super.layout()
        slider.isHidden = bounds.width < 620
        explainCut()
        arrange()
        let y = (bounds.height - Height.control) / 2
        fonts?.frame = CGRect(x: right, y: y, width: zoomLeft - right - 8, height: Height.control)
        minus.frame = CGRect(x: zoomLeft - 2, y: y, width: 26, height: Height.control)
        slider.frame = CGRect(x: zoomLeft + 26, y: y + 4, width: 100, height: 16)
        plus.frame = CGRect(x: bounds.width - 78, y: y, width: 26, height: Height.control)
        percent.frame = CGRect(x: bounds.width - 52, y: y, width: 46, height: Height.control)
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        Palette.hairline.setFill()
        CGRect(x: 0, y: 0, width: bounds.width, height: 1).fill()
        var x: CGFloat = 14
        func put(_ text: String, _ color: NSColor) {
            (text as NSString).draw(at: NSPoint(x: x, y: 6), withAttributes: [.font: Typeface.digits, .foregroundColor: color])
            x += width(text) + 20
        }
        for own in places {
            if own.item == pressed {
                Palette.pressed.setFill()
                NSBezierPath(roundedRect: own.rect.insetBy(dx: 0, dy: 3), xRadius: Radius.control, yRadius: Radius.control).fill()
            }
            put(text(own.item), Palette.secondaryText)
        }
        if let message {
            let style = NSMutableParagraphStyle()
            style.lineBreakMode = .byTruncatingTail
            let look: [NSAttributedString.Key: Any] = [.font: Typeface.digits, .foregroundColor: message.isUrgent ? Palette.danger : Palette.accent, .paragraphStyle: style]
            (message.text as NSString).draw(in: CGRect(x: x, y: 6, width: max(0, right - 12 - x), height: 16), withAttributes: look)
        }
        let zoom = NSAttributedString(string: zoomText, attributes: [.font: Typeface.digits, .foregroundColor: Palette.secondaryText])
        zoom.draw(at: NSPoint(x: percent.frame.midX - zoom.size().width / 2, y: 6))
    }
}

/// 상태줄에서 누를 수 있는 글 하나
private final class StatusItem: NSAccessibilityElement {
    private let act: @MainActor () -> Void

    @MainActor
    init(label: String, rect: CGRect, in view: NSView, act: @escaping @MainActor () -> Void) {
        self.act = act
        super.init()
        setAccessibilityParent(view)
        setAccessibilityRole(.button)
        setAccessibilityLabel(label)
        setAccessibilityFrameInParentSpace(rect)
    }

    override func accessibilityPerformPress() -> Bool {
        let act = act
        MainActor.assumeIsolated { act() }
        return true
    }
}
