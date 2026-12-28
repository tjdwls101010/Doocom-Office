import AppKit
import DesignSystem

/// 타이머는 부를 것을 붙든다. 상태줄을 그대로 주면 닫은 창과 문서가 사라지지 않는다.
@MainActor
private final class Ticker: NSObject {
    private weak var bar: StatusBarView?
    init(_ bar: StatusBarView) { self.bar = bar }
    @objc func tick(_ timer: Timer) { if let bar { bar.tick() } else { timer.invalidate() } }
}

/// 아래의 상태줄: 쪽·구역·줄·칸·글자 수, 알릴 말, 확대
@MainActor
final class StatusBarView: Surface, ShowsAccent {
    static let height: CGFloat = 26

    /// 폭이 모자라면 뒤의 것부터 숨긴다.
    enum Item: Int, CaseIterable {
        case page, characters, place, saved

        /// 누르면 할 일과 그 도움말
        var command: CommandID? { switch self { case .page: "edit.go-to"; case .characters: "file.information"; case .place, .saved: nil } }
        var help: String? { switch self { case .page: "다른 쪽으로 가기"; case .characters: "문서 정보와 통계 보기"; case .place, .saved: nil } }
    }
    /// 보이는 것들의 자리. 누를 곳과 도움말과 화면을 읽어 주는 기능이 함께 쓴다.
    private var places: [(item: Item, rect: CGRect)] = []
    private var pressed: Item?
    private let parts = SpokenParts()
    private let host: CommandHost
    private var state = DocumentState()
    private(set) var message: (text: String, isUrgent: Bool)?
    /// 알림 뒤에 놓는 단추의 이름과 할 일
    typealias Act = (title: String, does: @MainActor () -> Void)
    private(set) var act: ToolButton?
    /// 얼마나 했는가(0...1). 뒤에서 하는 일이 있을 때만 막대로 보인다.
    private(set) var fraction: Double?
    private static let bar: CGFloat = 80
    private let slider = NSSlider()
    private let minus: ToolButton
    private let plus: ToolButton
    private let percent: ToolButton
    /// 이 Mac에 없는 글꼴이 있을 때만 있다. 단추의 이름은 바꿀 수 없어 수가 바뀌면 새로 만든다.
    private var fonts: ToolButton?
    var fontsPlace: CGRect { fonts?.frame ?? CGRect(x: zoomLeft, y: 0, width: 0, height: bounds.height) }
    /// 두컴 AI가 일하는 중이거나 확인할 곳이 남았을 때만 있다.
    private var assist: ToolButton?
    var onAssist: () -> Void = {}
    /// 새 버전이 있을 때만 있다.
    private var update: ToolButton?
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
        super.init(Palette.frame)
        (slider.controlSize, slider.trackFillColor) = (.mini, Palette.fieldBorder)
        slider.target = self
        slider.action = #selector(slid)
        slider.setAccessibilityLabel("확대")
        slider.refusesFirstResponder = true
        percent.opensOnPress = true
        for view in [minus, plus, percent] { view.toolTip = view.title }
        for view in [slider, minus, plus, percent] as [NSView] { addSubview(view) }
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("상태줄")
        NotificationCenter.default.addObserver(self, selector: #selector(showUpdate), name: Updates.changed, object: nil)
        showUpdate()
    }

    /// 조용히 있다. 화면을 읽어 주는 기능에도 스스로 말하지 않는다.
    @objc private func showUpdate() {
        let title = Updates.shared.badge
        guard update?.title != title else { return }
        update?.removeFromSuperview()
        update = title.map { title in
            let own = ToolButton(title, icon: nil, look: .menu) { [host] _ in host.perform("app.update") }
            own.toolTip = "업데이트 창 열기"
            addSubview(own)
            return own
        }
        needsLayout = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Self.height) }

    func update(_ state: DocumentState) {
        guard state != self.state else { return }
        self.state = state
        saved = savedNow
        if fonts?.title != fontsTitle { makeFonts() }
        if assist?.title != assistTitle { makeAssist() }
        (slider.minValue, slider.maxValue) = (log(state.zoomRange.lowerBound), log(state.zoomRange.upperBound))
        slider.doubleValue = log(state.zoom)
        percent.setAccessibilityValue(zoomText)
        // 막대의 값은 비율의 로그라 그대로 읽으면 뜻이 없다.
        slider.setAccessibilityValueDescription(zoomText)
        tellValue()
        arrange()
    }

    /// 마지막 저장. 시간이 가면 저절로 달라지므로 재어 둔 폭과 그리는 글이 어긋나지 않게 들고 있는다.
    private var saved: String?
    private var savedNow: String? { SavedWords.tell(state.saved, isEdited: state.engine.modified) }
    private var clock: Timer?

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        clock?.invalidate()
        clock = window == nil ? nil : Timer(timeInterval: 15, target: Ticker(self), selector: #selector(Ticker.tick), userInfo: nil, repeats: true)
        clock.map { RunLoop.main.add($0, forMode: .common) }
    }

    func tick() {
        guard saved != savedNow else { return }
        saved = savedNow
        tellValue()
        arrange()
    }

    /// 지금 알림도 값에 넣는다. 알리는 순간을 놓쳤어도 상태줄에 가면 읽을 수 있다.
    private func tellValue() { setAccessibilityValue((shown.map(text) + [message?.text].compactMap { $0 }).joined(separator: ", ")) }

    /// 글이 창의 양끝에서 떨어지는 거리. 창 모서리의 곡선은 macOS와 도구 막대에 따라 다르므로 시스템에 묻는다. 물을 수 없는 macOS 14와 15에서는 넉넉히 둔다.
    private var edges: (left: CGFloat, right: CGFloat) {
        guard #available(macOS 26, *) else { return (Space.huge, Space.huge) }
        let own = edgeInsets(for: .safeArea(cornerAdaptation: .horizontal))
        return (max(Space.medium, own.left), max(Space.medium, own.right))
    }

    /// 보이는 것들의 자리를 다시 잡는다.
    private func arrange() {
        var x = edges.left
        let old = places
        places = shown.map { item in
            defer { x += width(text(item)) + 20 }
            return (item, CGRect(x: x - 6, y: 0, width: width(text(item)) + 12, height: bounds.height))
        }
        if places.map(\.item) != old.map(\.item) || places.map(\.rect) != old.map(\.rect) {
            // 상태줄 전체의 도움말도 함께 지워진다. 아래에서 다시 정한다.
            toolTip = nil
            removeAllToolTips()
            for own in places where own.item.help != nil || own.item == .saved { addToolTip(own.rect, owner: self, userData: nil) }
            window?.invalidateCursorRects(for: self)
            explainCut()
        }
        if let act {
            let size = act.intrinsicContentSize
            act.frame = CGRect(x: min(messageLeft + messageWidth + 8, right - 12 - size.width), y: (bounds.height - Height.control) / 2, width: size.width, height: Height.control)
        }
        needsDisplay = true
    }

    /// 알림이 시작하는 곳. 앞에 있는 글들의 다음이다.
    private var messageLeft: CGFloat { (places.last.map { $0.rect.maxX - 6 } ?? edges.left - 20) + 20 }
    /// 알림과 막대가 차지하는 폭. 자리가 모자라면 글을 줄인다.
    private var messageWidth: CGFloat { min(message.map { width($0.text) } ?? 0, textRoom) + (fraction == nil ? 0 : Self.bar + 10) }
    private var textRoom: CGFloat { max(0, right - 12 - messageLeft - (act.map { $0.intrinsicContentSize.width + 8 } ?? 0) - (fraction == nil ? 0 : Self.bar + 10)) }

    @objc func view(_ view: NSView, stringForToolTip tag: NSView.ToolTipTag, point: NSPoint, userData data: UnsafeMutableRawPointer?) -> String { item(at: point)?.help ?? (places.first { $0.rect.contains(point) }?.item == .saved ? SavedWords.exact(state.saved) : nil) ?? "" }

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
        let own = places.filter { $0.item.command != nil }.map { place in
            SpokenParts.Part("\(text(place.item)), \(place.item.help ?? "")", .button, isChosen: false, frame: place.rect) { [host] in place.item.command.map(host.perform) }
        }
        return parts.elements(of: self, own) + (super.accessibilityChildren() ?? [])
    }

    private var fontsTitle: String? { state.missingFonts.isEmpty ? nil : "대체 글꼴 \(state.missingFonts.count)" }

    /// 판이 보이면 일하는 중이라는 말은 거기에 있다.
    private var assistTitle: String? { state.assist.isWorking ? (state.panels.assist ? nil : "두컴 AI가 일하는 중") : state.assist.left > 0 ? "확인할 곳 \(state.assist.left)" : nil }

    private func makeAssist() {
        assist?.removeFromSuperview()
        assist = assistTitle.map { title in
            let own = ToolButton(title, icon: nil, look: .menu) { [weak self] _ in self?.onAssist() }
            own.toolTip = state.assist.isWorking ? "두컴 AI 보기" : "두컴 AI가 고치고 아직 확인하지 않은 곳. 저장하면 보이는 대로 저장됩니다"
            addSubview(own)
            return own
        }
        needsLayout = true
    }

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
    ///
    /// `isQuiet`면 화면을 읽어 주는 사람에게 말하지 않는다. 진행은 상태줄에 가면 읽을 수 있다.
    func say(_ text: String?, isUrgent: Bool = false, act: Act? = nil, stays: Bool = false, isQuiet: Bool = false, fraction: Double? = nil) {
        self.fraction = fraction
        if self.act?.title != act?.title || !stays { show(act) }
        let isNew = message?.text != text
        message = text.map { ($0, isUrgent) }
        explainCut()
        arrange()
        if isNew, !isQuiet { Announcer.say(text, from: self) }
        tellValue()
        needsDisplay = true
    }

    private func show(_ own: Act?) {
        act?.removeFromSuperview()
        act = own.map { own in
            let button = ToolButton(own.title, icon: nil, look: .named) { _ in own.does() }
            addSubview(button)
            return button
        }
        needsLayout = true
    }

    @objc private func slid() { onZoom(exp(slider.doubleValue)) }

    private var zoomText: String { "\(Int((state.zoom * 100).rounded()))%" }

    func text(_ item: Item) -> String {
        switch item {
        case .page: "\(state.page) / \(state.engine.pages) 쪽"
        case .characters: "\(state.engine.characters.formatted())자"
        case .place: "\(state.place.section)구역 · \(state.place.line)줄 · \(state.place.column)칸"
        case .saved: saved ?? ""
        }
    }

    private func width(_ text: String) -> CGFloat { (text as NSString).size(withAttributes: [.font: Typeface.digits]).width.rounded(.up) }

    /// 확대 도구의 왼쪽 끝
    private var zoomLeft: CGFloat { bounds.width - (slider.isHidden ? 104 : 204) - (edges.right - Space.medium) }

    /// 알릴 말이 쓸 수 있는 오른쪽 끝
    private var right: CGFloat { assistLeft - (update.map { $0.intrinsicContentSize.width + 8 } ?? 0) }
    private var assistLeft: CGFloat { fontsLeft - (assist.map { $0.intrinsicContentSize.width + 8 } ?? 0) }
    private var fontsLeft: CGFloat { zoomLeft - (fonts.map { $0.intrinsicContentSize.width + 8 } ?? 0) }

    private var room: CGFloat { right - edges.left - 14 }

    /// 자리가 모자라 다 보이지 못하는 알림은 도움말로도 보인다.
    private func explainCut() { toolTip = message.flatMap { width($0.text) > min(room, max(textRoom, 0)) ? $0.text : nil } }

    private var shown: [Item] {
        let room = self.room - (message.map { width($0.text) + 24 } ?? 0) - (act.map { $0.intrinsicContentSize.width + 8 } ?? 0) - (fraction == nil ? 0 : Self.bar + 10)
        // 모든 쪽 보기에서는 커서가 보이지 않아 줄과 칸을 말할 것이 없다.
        let items = Item.allCases.filter { ($0 != .place || !state.view.allPages) && ($0 != .saved || saved != nil) }
        let groups = items.map { Folding.Group(widths: [width(text($0)) + 20, 0], importance: -$0.rawValue) }
        return zip(items, Folding.levels(groups, in: room)).filter { $1 == 0 }.map(\.0)
    }

    override func layout() {
        super.layout()
        slider.isHidden = bounds.width < 620
        explainCut()
        arrange()
        let y = (bounds.height - Height.control) / 2
        fonts?.frame = CGRect(x: fontsLeft, y: y, width: zoomLeft - fontsLeft - 8, height: Height.control)
        assist?.frame = CGRect(x: assistLeft, y: y, width: fontsLeft - assistLeft - 8, height: Height.control)
        update?.frame = CGRect(x: right, y: y, width: assistLeft - right - 8, height: Height.control)
        minus.frame = CGRect(x: zoomLeft - 2, y: y, width: 26, height: Height.control)
        slider.frame = CGRect(x: zoomLeft + 26, y: y + 4, width: 100, height: 16)
        let end = bounds.width - (edges.right - Space.medium)
        plus.frame = CGRect(x: end - 78, y: y, width: 26, height: Height.control)
        percent.frame = CGRect(x: end - 52, y: y, width: 46, height: Height.control)
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        Palette.hairline.setFill()
        CGRect(x: 0, y: 0, width: bounds.width, height: 1).fill()
        var x = edges.left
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
            let look: [NSAttributedString.Key: Any] = [.font: Typeface.digits, .foregroundColor: message.isUrgent ? Palette.danger : Palette.text, .paragraphStyle: style]
            (message.text as NSString).draw(in: CGRect(x: x, y: 6, width: min(textRoom, width(message.text) + 1), height: 16), withAttributes: look)
            if let fraction {
                let track = CGRect(x: x + min(textRoom, width(message.text)) + 10, y: bounds.midY - 2, width: Self.bar, height: 4)
                Palette.pressed.setFill()
                NSBezierPath(roundedRect: track, xRadius: 2, yRadius: 2).fill()
                accents.fill.setFill()
                NSBezierPath(roundedRect: CGRect(x: track.minX, y: track.minY, width: max(4, track.width * fraction), height: 4), xRadius: 2, yRadius: 2).fill()
            }
        }
        let zoom = NSAttributedString(string: zoomText, attributes: [.font: Typeface.digits, .foregroundColor: Palette.secondaryText])
        zoom.draw(at: NSPoint(x: percent.frame.midX - zoom.size().width / 2, y: 6))
    }
}
