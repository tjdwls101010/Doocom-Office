import AppKit
import DesignSystem

/// 아래의 상태줄: 쪽·읽기 전용이나 암호·구역·줄·칸·글자 수, 알릴 말, 확대
@MainActor
final class StatusBarView: Surface, ShowsAccent, Ticks {
    static let height: CGFloat = 26

    /// 폭이 모자라면 뒤의 것부터 숨긴다. `bound`는 숨기지 않고 짧은 말로 줄인다.
    enum Item: Int, CaseIterable {
        case page, bound, characters, place, saved

        /// 누르면 할 일
        var command: CommandID? { switch self { case .page: "edit.go-to"; case .characters: "file.information"; case .bound, .place, .saved: nil } }
    }
    /// 보이는 것들의 자리. 누를 곳과 도움말과 화면을 읽어 주는 기능이 함께 쓴다.
    private var places: [(item: Item, text: String, rect: CGRect)] = []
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
    private let minus: ToolButton
    private let plus: ToolButton
    /// 배율. 고르거나 직접 친다. 보이는 수는 반올림한 것이라, 고치지 않고 Return을 누르면 배율은 그대로다.
    let percent: NumberField
    /// 막대 하나보다 할 일이 분명한 단추들. 좁아지면 앞의 묶음부터 숨는다. 모두 보기 메뉴에 있다.
    static let sets: [[CommandID]] = [["view.zoom.page", "view.zoom.width", "view.zoom.actual"], ["view.pages.one", "view.pages.two", "view.pages.scroll"]]
    private let sets: [[(id: CommandID, button: ToolButton)]]
    /// 숨은 묶음의 수
    private var folded = 0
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
        sets = Self.sets.map { $0.map { id in
            let command = CommandTable[id]
            return (id, ToolButton(command.title, icon: command.icon, isToggle: true) { _ in host.perform(id) })
        } }
        var zoom: (CGFloat) -> Void = { _ in }
        percent = NumberField("확대 비율", unit: .percent, range: 25...500, step: 5, presets: [50, 75, 100, 125, 150, 200], width: 64, usual: 100, refusal: .clamps) { zoom(CGFloat($0 / 100)) }
        super.init(Palette.frame)
        zoom = { [weak self] in self?.onZoom($0) }
        percent.onFinish = { [weak host] in host?.returnToDocument() }
        percent.otherMenu = { [weak self, weak host] in
            guard let self, let host, self.state.view.allPages else { return nil }
            let menu = NSMenu()
            for id in ["view.zoom.in", "view.zoom.out"] as [CommandID] { menu.addItem(MainMenu.item(CommandTable[id], keymap: host.keymap)) }
            return menu
        }
        // 자리는 여기서 정한다.
        NSLayoutConstraint.deactivate(percent.constraints)
        percent.translatesAutoresizingMaskIntoConstraints = true
        tellKeys()
        for own in sets.joined() { own.button.isSlim = true }
        for view in [minus, percent, plus] as [NSView] + sets.flatMap({ $0.map(\.button) }) { addSubview(view) }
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
            own.toolTip = "업데이트 윈도우 열기"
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
        percent.range = Double(state.zoomRange.lowerBound * 100)...Double(state.zoomRange.upperBound * 100)
        percent.show(Double((state.zoom * 100).rounded()))
        for (id, button) in sets.joined() {
            let command = CommandTable[id]
            button.show(command.check?(state) ?? .off)
            button.isEnabled = command.unavailable(in: state) == nil
        }
        tellKeys()
        tellValue()
        fold()
        arrange()
    }

    /// 단추마다 이름과 단축키를 말한다. 설정에서 단축키를 바꾸면 다시 부른다.
    func tellKeys() {
        let ends: [(id: CommandID, button: ToolButton)] = [("view.zoom.out", minus), ("view.zoom.in", plus)]
        for (id, button) in ends + sets.joined() { button.toolTip = ControlSet.tip(CommandTable[id], state, host.keymap) }
    }

    /// 쪽 번호와, 있으면 새 버전과 AI와 글꼴의 단추까지 보이고 남는 만큼만 둔다. 글자 수와 저장 시각은 이것들보다 먼저 숨는다. 알림의 몫은 있든 없든 늘 비워 둔다: 말이 뜰 때마다 단추가 드나들면 누르려던 것이 달아난다.
    private func fold() {
        let extras = [update, assist, fonts].compactMap { $0 }.reduce(0) { $0 + $1.intrinsicContentSize.width + 8 }
        let bound = state.bound.map { width($0.short) + 20 } ?? 0
        let left = edges.left + width(text(.page)) + 20 + bound + extras + Self.told
        let old = folded
        folded = (0...sets.count).first { left <= bounds.width - trailing - toolsWidth(folded: $0) } ?? sets.count
        for (index, set) in sets.enumerated() { set.forEach { $0.button.isHidden = index < folded } }
        if folded != old { needsLayout = true }
    }

    /// 알림이 적어도 쓸 폭
    private static let told: CGFloat = 160
    private static let (button, field, divider): (CGFloat, CGFloat, CGFloat) = (26, 64, 13)
    private func toolsWidth(folded: Int) -> CGFloat { Self.button * 2 + Self.field + CGFloat(sets.count - folded) * (Self.divider + Self.button * 3) }
    /// 도구의 오른쪽에 두는 여백
    private var trailing: CGFloat { edges.right - Space.medium + 6 }

    /// 마지막 저장. 시간이 가면 저절로 달라지므로 재어 둔 폭과 그리는 글이 어긋나지 않게 들고 있는다.
    private var saved: String?
    private var savedNow: String? { SavedWords.tell(state.saved, isEdited: state.engine.modified) }
    private var clock: Timer?

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        clock?.invalidate()
        clock = window == nil ? nil : Ticker.start(for: self)
    }

    func tick() {
        guard saved != savedNow else { return }
        saved = savedNow
        tellValue()
        arrange()
    }

    /// 지금 알림도 값에 넣는다. 알리는 순간을 놓쳤어도 상태줄에 가면 읽을 수 있다.
    private func tellValue() { setAccessibilityValue((shown.map { $0.item == .bound ? text(.bound) : $0.text } + [message?.text].compactMap { $0 }).joined(separator: ", ")) }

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
        places = shown.map { item, text in
            defer { x += width(text) + 20 }
            return (item, text, CGRect(x: x - 6, y: 0, width: width(text) + 12, height: bounds.height))
        }
        if places.map(\.item) != old.map(\.item) || places.map(\.rect) != old.map(\.rect) {
            // 상태줄 전체의 도움말도 함께 지워진다. 아래에서 다시 정한다.
            toolTip = nil
            removeAllToolTips()
            for own in places where help(own.item) != nil { addToolTip(own.rect, owner: self, userData: nil) }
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
    /// 알림이 쓸 수 있는 폭
    var messageRoom: CGFloat { textRoom }
    private var textRoom: CGFloat { max(0, right - 12 - messageLeft - (act.map { $0.intrinsicContentSize.width + 8 } ?? 0) - (fraction == nil ? 0 : Self.bar + 10)) }

    @objc func view(_ view: NSView, stringForToolTip tag: NSView.ToolTipTag, point: NSPoint, userData data: UnsafeMutableRawPointer?) -> String { places.first { $0.rect.contains(point) }.flatMap { help($0.item) } ?? "" }

    private func help(_ item: Item) -> String? {
        switch item {
        case .page: "다른 쪽으로 가기"
        case .bound: state.bound?.told
        case .characters: state.picked.map { "공백 제외 \($0.charactersWithoutSpaces.formatted())자 · 원고지 \(Dialogs.sheets($0.characters))\n문서 전체 \(state.engine.characters.formatted())자" } ?? "문서 정보와 통계 보기"
        case .place: nil
        case .saved: SavedWords.exact(state.saved)
        }
    }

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

    /// 누르면 하는 일. 고른 글의 수는 도움말에만 있어 여기서도 말한다.
    private func spoken(_ item: Item) -> String {
        let help = help(item)?.replacing("\n", with: ", ") ?? ""
        return item == .characters && state.picked != nil ? "\(help), 문서 정보와 통계 보기" : help
    }

    override func accessibilityChildren() -> [Any]? {
        let own = places.filter { $0.item.command != nil }.map { place in
            SpokenParts.Part("\(place.text), \(spoken(place.item))", .button, isChosen: false, frame: place.rect) { [host] in place.item.command.map(host.perform) }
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
            own.toolTip = state.assist.isWorking ? "두컴 AI 보기" : "두컴 AI가 고친 후 아직 확인하지 않은 곳입니다. 저장하면 보이는 대로 저장됩니다"
            addSubview(own)
            return own
        }
        needsLayout = true
    }

    private func makeFonts() {
        fonts?.removeFromSuperview()
        fonts = fontsTitle.map { title in
            let own = ToolButton(title, icon: nil, look: .menu) { [host] _ in host.perform("tools.missing-fonts") }
            own.toolTip = "이 Mac에 없어 다른 글꼴로 표시하는 글꼴"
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

    func text(_ item: Item) -> String {
        switch item {
        case .page: "\(state.page) / \(state.engine.pages) 쪽"
        case .bound: state.bound?.told ?? ""
        case .characters: state.picked.map { "\($0.characters.formatted())자 선택" } ?? "\(state.engine.characters.formatted())자"
        case .place: "\(state.place.section)구역 · \(state.place.line)줄 · \(state.place.column)칸"
        case .saved: saved ?? ""
        }
    }

    private func width(_ text: String) -> CGFloat { (text as NSString).size(withAttributes: [.font: Typeface.digits]).width.rounded(.up) }

    /// 확대 도구의 왼쪽 끝
    private var zoomLeft: CGFloat { bounds.width - trailing - toolsWidth(folded: folded) - 4 }

    /// 알릴 말이 쓸 수 있는 오른쪽 끝
    private var right: CGFloat { assistLeft - (update.map { $0.intrinsicContentSize.width + 8 } ?? 0) }
    private var assistLeft: CGFloat { fontsLeft - (assist.map { $0.intrinsicContentSize.width + 8 } ?? 0) }
    private var fontsLeft: CGFloat { zoomLeft - (fonts.map { $0.intrinsicContentSize.width + 8 } ?? 0) }

    private var room: CGFloat { right - edges.left - 14 }

    /// 자리가 모자라 다 보이지 못하는 알림은 도움말로도 보인다.
    private func explainCut() { toolTip = message.flatMap { width($0.text) > min(room, max(textRoom, 0)) ? $0.text : nil } }

    private var shown: [(item: Item, text: String)] {
        // 고른 글자 수는 고른 동안 보려는 것이다. 긴 알림은 남은 자리에 줄여 보이고(적어도 `told`), 다 보이지 못하면 도움말에 있다.
        let kept = state.picked == nil ? 0 : width(text(.page)) + width(text(.characters)) + 40 + (state.bound.map { width($0.short) + 20 } ?? 0)
        let told = message.map { min(width($0.text) + 24, max(Self.told, self.room - kept)) } ?? 0
        let room = self.room - told - (act.map { $0.intrinsicContentSize.width + 8 } ?? 0) - (fraction == nil ? 0 : Self.bar + 10)
        // 모든 쪽 보기에서는 커서가 보이지 않아 줄과 칸을 말할 것이 없다.
        let items = Item.allCases.filter { ($0 != .place || !state.view.allPages) && ($0 != .saved || saved != nil) && ($0 != .bound || state.bound != nil) }
        let short = { (item: Item) in item == .bound ? self.state.bound?.short : nil }
        // 글자 수를 숨기기 전에 긴 말부터 줄인다.
        let groups = items.map { Folding.Group(widths: [width(text($0)) + 20, short($0).map { width($0) + 20 } ?? 0], importance: $0 == .bound ? -2 * Item.characters.rawValue - 1 : -2 * $0.rawValue) }
        return zip(items, Folding.levels(groups, in: room)).compactMap { item, level in level == 0 ? (item, text(item)) : short(item).map { (item, $0) } }
    }

    override func layout() {
        super.layout()
        fold()
        explainCut()
        arrange()
        let y = (bounds.height - Height.control) / 2
        fonts?.frame = CGRect(x: fontsLeft, y: y, width: zoomLeft - fontsLeft - 8, height: Height.control)
        assist?.frame = CGRect(x: assistLeft, y: y, width: fontsLeft - assistLeft - 8, height: Height.control)
        update?.frame = CGRect(x: right, y: y, width: assistLeft - right - 8, height: Height.control)
        var x = zoomLeft + 4
        minus.frame = CGRect(x: x, y: y, width: Self.button, height: Height.control)
        percent.frame = CGRect(x: x + Self.button, y: (bounds.height - 20) / 2, width: Self.field, height: 20)
        plus.frame = CGRect(x: x + Self.button + Self.field, y: y, width: Self.button, height: Height.control)
        x += Self.button * 2 + Self.field
        dividers = []
        for set in sets.dropFirst(folded) {
            dividers.append(x + Self.divider / 2)
            x += Self.divider
            for (_, own) in set {
                own.frame = CGRect(x: x + 1, y: (bounds.height - 20) / 2, width: Self.button - 2, height: 20)
                x += Self.button
            }
        }
        needsDisplay = true
    }

    /// 묶음 사이의 가는 선
    private var dividers: [CGFloat] = []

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
            put(own.text, own.item == .bound ? Palette.text : Palette.secondaryText)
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
        Palette.hairline.setFill()
        for x in dividers { CGRect(x: x.rounded(), y: 6, width: 1, height: bounds.height - 12).fill() }
    }
}
