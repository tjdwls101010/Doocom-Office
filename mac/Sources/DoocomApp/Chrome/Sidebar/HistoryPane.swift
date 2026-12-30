import AppKit
import DesignSystem
import DoocomKit

/// 열어 둔 동안 한 일의 목록. 누르면 그때의 문서로 간다. 디스크에는 남기지 않는다.
///
/// 줄의 자세한 말(쪽, 바뀐 글)은 보이는 줄만 그때 묻는다. 처음부터 다 물으면 긴 기록에서 목록을 열 때마다 멈춘다.
@MainActor
final class HistoryPane: SidebarList, Ticks {
    enum Row: Equatable {
        case step(HistoryStep)
        /// 바로 위의 줄까지 한 채로 저장했다.
        case saved(Date)
        case dropped(DroppedWork)
    }

    private weak var source: SidebarSource?
    private(set) var rows: [Row] = []
    /// 한 일의 줄마다의 차례. 문서를 연 시점과 저장한 자리는 세지 않는다.
    private var numbers: [UInt64: Int] = [:]
    private var version: UInt64?
    private var clock: Timer?
    let band: LaterBand

    init(source: SidebarSource) {
        self.source = source
        band = LaterBand { [weak source] in
            source?.dropTyping()
            source?.goToLatest()
            source?.returnToDocument()
        }
        super.init("기록", table: HistoryTable())
        band.translatesAutoresizingMaskIntoConstraints = false
        band.isHidden = true
        addSubview(band)
        NSLayoutConstraint.activate([
            band.topAnchor.constraint(equalTo: topAnchor), band.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.small), band.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.small),
        ])
        (table as? HistoryTable)?.menuOf = { [weak self] in self?.menu($0) }
        (table as? HistoryTable)?.onPress = { [weak self] row in
            guard let self, case .step(let own) = self.rows[row], !own.isNow else { return }
            self.source?.dropTyping()
        }
    }

    /// 달라진 것이 있을 때만 다시 읽는다. 지금 있는 줄이 보이게 따라간다.
    func reload() {
        guard let source else { return }
        guard source.isEditable else { return explain("편집할 수 없는 문서라 기록이 없습니다.") }
        explain(nil)
        guard version != source.historyVersion else { return tellTimes() }
        version = source.historyVersion
        let own = source.history
        let later = own.leftBehind.lost + own.leftBehind.inFile
        band.show(later)
        let moved = lower(later > 0)
        numbers = Dictionary(uniqueKeysWithValues: own.steps.filter { $0.kind == .done }.enumerated().map { ($1.id, $0 + 1) })
        rows = own.steps.flatMap { step in [.step(step)] + (step.saved.map { [.saved($0)] } ?? []) } + own.dropped.map(Row.dropped)
        table.reloadData()
        showNow()
        // 누른 줄이 마우스 밑에 그대로 있게, 띠가 밀어낸 만큼 굴린다.
        if moved != 0, let clip = table.enclosingScrollView?.contentView {
            layoutSubtreeIfNeeded()
            clip.scroll(to: clip.constrainBoundsRect(clip.bounds.offsetBy(dx: 0, dy: moved)).origin)
            table.enclosingScrollView?.reflectScrolledClipView(clip)
            if table.selectedRow >= 0 { table.scrollRowToVisible(table.selectedRow) }
        }
    }

    /// 띠를 두거나 거두고, 목록이 내려간 만큼을 준다.
    private func lower(_ hasBand: Bool) -> CGFloat {
        let old = top.constant
        (band.isHidden, top.constant) = (!hasBand, hasBand ? LaterBand.height + Space.tiny : 0)
        return top.constant - old
    }

    private func showNow() { show(row: rows.firstIndex { if case .step(let own) = $0 { own.isNow } else { false } }) }

    override var count: Int { rows.count }

    override func rowHeight(_ index: Int) -> CGFloat {
        switch rows[index] {
        case .step(let own): own.kind == .done ? 40 : 28
        case .saved: 24
        case .dropped: 28
        }
    }

    /// 버린 작업은 화살표로만 고른다. 누르는 것은 그 줄의 단추다.
    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool {
        switch rows[row] {
        case .step: true
        case .saved: false
        case .dropped: NSApplication.shared.currentEvent?.type != .leftMouseDown
        }
    }

    override func cell(_ index: Int) -> NSView {
        switch rows[index] {
        case .step(let own): step(own)
        case .saved(let at): divider(at)
        case .dropped(let own): dropped(own)
        }
    }

    private func step(_ own: HistoryStep) -> NSView {
        let detail = own.kind == .done ? source?.historyDetail(own.id) : nil
        // 되돌린 줄도 돌아가려면 읽어야 한다. 옅어지되 꺼진 것처럼 보이지는 않는다.
        let name = Label(Self.name(own), own.isNow ? Typeface.strong : Typeface.body, own.isUndone ? Palette.secondaryText : Palette.text)
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let when = Label(SavedWords.ago(own.at), Typeface.digits, Palette.secondaryText)
        var title: [NSView] = [name, spacer(), when]
        if own.taken != nil, let icon = CommandTable["view.assist"].icon {
            let picture = NSImageView(image: icon.image(points: 10))
            picture.contentTintColor = name.textColor
            picture.setContentHuggingPriority(.required, for: .horizontal)
            title.insert(picture, at: 0)
        }
        let first = row(title, spacing: Space.tiny)
        let told = own.kind == .done ? Self.told(own, detail) : nil
        let words = column([first] + (told.map { [$0] } ?? []), spacing: 1)
        for own in [first] + (told.map { [$0] } ?? []) { own.widthAnchor.constraint(equalTo: words.widthAnchor).isActive = true }
        // 이름의 왼쪽 끝이 줄마다 맞게, 번호는 가장 긴 것의 폭에 오른쪽으로 맞춘다.
        let number = Label(numbers[own.id].map(String.init) ?? "", Typeface.digits, Palette.placeholder)
        number.alignment = .right
        let width = ("\(max(numbers.count, 1))" as NSString).size(withAttributes: [.font: Typeface.digits]).width.rounded(.up) + 4
        number.widthAnchor.constraint(equalToConstant: width).isActive = true
        let line = row([number, words], spacing: 6)
        line.alignment = .firstBaseline
        line.edgeInsets = NSEdgeInsets(top: told == nil ? 6 : 4, left: Space.medium, bottom: 4, right: Space.large)
        words.setContentHuggingPriority(.defaultLow, for: .horizontal)
        let compared = own.isNow ? nil : self.compared(.step(own.id), own)
        let spoken = [numbers[own.id].map { "\($0)번" }, Self.name(own), told?.spoken, detail?.page.map { "\($0)쪽" }].compactMap { $0 }.filter { !$0.isEmpty }
        let state = own.isNow ? "지금" : own.isUndone ? "되돌린 작업" : nil
        return HistoryRow(line, when: when, at: own.at, told: told, compare: compared.map(compareButton)) { time in
            line.toolTip = [Self.name(own), told?.text ?? "", Self.time(own.at)].filter { !$0.isEmpty }.joined(separator: "\n")
            if let compared { line.setAccessibilityCustomActions([Self.spoken(compared)]) }
            line.setAccessibilityElement(true)
            line.setAccessibilityRole(.staticText)
            line.setAccessibilityLabel((spoken + [time] + [state].compactMap { $0 }).joined(separator: ", "))
        }
    }

    /// 저장한 자리의 선
    private func divider(_ at: Date) -> NSView {
        let text = Label("\(SavedWords.ago(at)) 저장", Typeface.label, Palette.secondaryText)
        let (left, right) = (Hairline(), Hairline())
        let line = row([left, text, right], spacing: Space.small)
        left.widthAnchor.constraint(equalTo: right.widthAnchor).isActive = true
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.large)
        // 도움말은 화면을 읽어 주는 기능도 읽는다. 읽히는 것은 글이다.
        (line.toolTip, text.toolTip) = ("\(Self.time(at)) 저장", "\(Self.time(at)) 저장")
        return HistoryRow(line, when: text, at: at, suffix: " 저장", told: nil, compare: compareButton(compared(.saved, nil, at)), covers: false) { _ in }
    }

    // MARK: 때

    /// 때는 저절로 달라진다. 그 글만 고친다: 줄을 새로 만들면 마우스와 초점이 있던 자리를 잃는다.
    func tellTimes(now: Date = .now) {
        guard !isHiddenOrHasHiddenAncestor else { return }
        table.enumerateAvailableRowViews { _, index in (table.view(atColumn: 0, row: index, makeIfNecessary: false) as? HistoryRow)?.tell(now) }
    }

    func tick() { tellTimes() }

    override func viewDidUnhide() {
        super.viewDidUnhide()
        tellTimes()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        clock?.invalidate()
        clock = window == nil ? nil : Ticker.start(for: self)
    }

    /// 견주기 시작하는 일. 줄의 단추와 오른쪽 단추의 메뉴가 함께 쓴다.
    private func compared(_ past: EngineSession.Past, _ own: HistoryStep?, _ saved: Date? = nil) -> () -> Void {
        let name = saved.map { "\(Self.time($0)) 저장 시점" } ?? own.map { $0.kind == .done ? "\(Self.time($0.at)) 시점" : Self.name($0) } ?? ""
        return { [weak self] in self?.source?.compare(with: past, named: name) }
    }

    private static let compareTitle = "이 시점과 비교"
    private static func spoken(_ act: @escaping () -> Void) -> NSAccessibilityCustomAction { NSAccessibilityCustomAction(name: compareTitle) { act(); return true } }

    private func menu(_ index: Int) -> NSMenu? {
        let act: () -> Void
        switch rows[index] {
        case .step(let own) where !own.isNow: act = compared(.step(own.id), own)
        case .saved(let at): act = compared(.saved, nil, at)
        case .step, .dropped: return nil
        }
        let menu = NSMenu()
        menu.addItem(ActItem(Self.compareTitle, act))
        return menu
    }

    private func compareButton(_ act: @escaping () -> Void) -> ToolButton {
        let button = ToolButton(Self.compareTitle, icon: .symbol("plus.forwardslash.minus")) { _ in act() }
        (button.toolTip, button.isSlim) = (Self.compareTitle, true)
        return button
    }

    private func dropped(_ own: DroppedWork) -> NSView {
        let text = Label("삭제된 작업 \(own.count)개 · \(Self.time(own.at))", Typeface.label, Palette.secondaryText)
        text.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let back = ToolButton("복구", icon: nil, look: .menu) { [weak self] _ in self?.source?.restoreDropped(own.id) }
        back.toolTip = "작업이 삭제되기 직전의 문서로 복구합니다. 다시 되돌릴 수 있습니다"
        let line = row([text, spacer(), back])
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.small)
        return line
    }

    static func name(_ own: HistoryStep) -> String {
        switch own.kind {
        case .opened: "문서를 연 시점"
        case .oldest: "가장 오래된 시점"
        case .done: own.name
        }
    }

    /// 둘째 줄의 말. 두컴 AI가 한 일은 여러 곳이라 몇 곳인지만 말한다.
    static func told(_ own: HistoryStep, _ detail: HistoryDetail?) -> ChangeWords {
        if let taken = own.taken { return ChangeWords(page: detail?.page, "\(taken)곳", was: "", now: "", isQuiet: own.isUndone) }
        return ChangeWords(page: detail?.page, detail.flatMap(plain), was: detail.map(was) ?? "", now: detail.map(now) ?? "", isQuiet: own.isUndone)
    }
    /// 무엇이 무엇으로 바뀌었는지가 아니라, 그 자리에 있는 글
    private static func plain(_ own: HistoryDetail) -> String? { own.kind == .look ? own.text : nil }
    private static func was(_ own: HistoryDetail) -> String { own.kind == .object ? Dialogs.objectNames[own.was] ?? "" : own.kind == .text ? own.was : "" }
    private static func now(_ own: HistoryDetail) -> String { own.kind == .object ? Dialogs.objectNames[own.text] ?? "" : own.kind == .text ? own.text : "" }
    static func time(_ at: Date) -> String { at.formatted(Date.FormatStyle(locale: Locale(identifier: "ko_KR")).hour().minute()) }

    override func pick(_ index: Int) {
        // 처음 이전 시점으로 가면 목록이 띠만큼 내려올 수 있다. 습관대로 두 번 누른 둘째 누름이 옆의 줄을 고르지 않게 한다.
        guard case .step = rows[index], NSApplication.shared.currentEvent.map({ $0.type != .leftMouseUp || $0.clickCount < 2 }) ?? true else { return }
        follow(index)
        source?.returnToDocument()
    }

    override func enter(_ index: Int) {
        if case .dropped(let own) = rows[index] { source?.restoreDropped(own.id) } else { pick(index) }
    }

    override func follow(_ index: Int) {
        guard case .step(let own) = rows[index], let source else { return }
        source.travel(to: own.id)
        // 가지 못했으면(모양 창이 떠 있을 때) 지금 있는 줄로 돌아온다.
        if version == source.historyVersion { showNow() }
    }
}

/// 누르면 본문이나 숫자 칸이 초점을 잃으며 치던 것을 넣는다. 그러면 되돌려 둔 것들이 버려져, 누른 줄로 갈 수 없다. 다른 때로 갈 줄을 누르면 ⌘Z처럼 치던 것을 버린다.
@MainActor
final class HistoryTable: NSTableView {
    var onPress: (Int) -> Void = { _ in }
    var menuOf: (Int) -> NSMenu? = { _ in nil }
    override func menu(for event: NSEvent) -> NSMenu? {
        let row = row(at: convert(event.locationInWindow, from: nil))
        return row >= 0 ? menuOf(row) : nil
    }
    override func mouseDown(with event: NSEvent) {
        let row = row(at: convert(event.locationInWindow, from: nil))
        if row >= 0 { onPress(row) }
        super.mouseDown(with: event)
    }
}

/// 이전 시점에 가 있는 동안 목록 위에 붙어 있는 띠. 뒤에 무엇이 남았는지와 돌아가는 길을 말한다.
@MainActor
final class LaterBand: NSView {
    static let height: CGFloat = 28
    private let count = Label("", Typeface.label, Palette.secondaryText)

    init(_ act: @escaping () -> Void) {
        super.init(frame: .zero)
        fixed(height: Self.height)
        let go = ToolButton("마지막 작업으로 이동", icon: nil, look: .menu) { _ in act() }
        count.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let line = row([count, spacer(), go], spacing: 1)
        line.edgeInsets = NSEdgeInsets(top: 0, left: 6, bottom: 0, right: 0)
        line.pin(to: self)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func draw(_ dirtyRect: NSRect) {
        Palette.hover.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill()
    }

    func show(_ later: Int) { count.stringValue = "이후 작업 \(later.formatted())개" }
}

/// 때가 저절로 달라지고, 마우스가 있는 동안에만 끝에 비교 단추가 보이는 줄. 줄마다 늘 보이면 목록이 단추로 찬다.
@MainActor
private final class HistoryRow: NSView {
    private let (when, at, suffix): (Label, Date, String)
    private let told: ChangeWords?
    private let button: ToolButton?
    /// 한 줄짜리에서는 단추가 때의 자리에 놓인다. 선은 글이 가운데라 가리지 않는다.
    private let covers: Bool
    private let describe: (_ time: String) -> Void

    init(_ content: NSView, when: Label, at: Date, suffix: String = "", told: ChangeWords?, compare button: ToolButton?, covers: Bool = true, _ describe: @escaping (_ time: String) -> Void) {
        ((self.when, self.at, self.suffix), self.told, self.button, self.covers, self.describe) = ((when, at, suffix), told, button, covers && told == nil, describe)
        super.init(frame: .zero)
        content.pin(to: self)
        describe(SavedWords.ago(at))
        guard let button else { return }
        button.translatesAutoresizingMaskIntoConstraints = false
        button.isHidden = true
        addSubview(button)
        NSLayoutConstraint.activate([button.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.small), button.centerYAnchor.constraint(equalTo: told?.centerYAnchor ?? centerYAnchor)])
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func tell(_ now: Date) {
        let time = SavedWords.ago(at, now: now)
        guard when.stringValue != time + suffix else { return }
        when.stringValue = time + suffix
        describe(time)
    }

    private func show(_ isOver: Bool) {
        button?.isHidden = !isOver
        told?.room = isOver ? button?.intrinsicContentSize.width ?? 0 : 0
        if covers { when.alphaValue = isOver ? 0 : 1 }
    }
    override func mouseEntered(with event: NSEvent) { show(true) }
    override func mouseExited(with event: NSEvent) { show(false) }
}

/// '1쪽 · − 3억 원  + 5억 원'. 좁으면 쪽은 남고 글이 줄어든다. 둘 다 길면 반씩 갖고, 하나가 짧으면 남는 것을 다른 쪽이 쓴다.
@MainActor
final class ChangeWords: NSView {
    private let parts: [(text: String, color: NSColor)]
    private let page: String?
    let spoken: String
    let text: String
    /// 오른쪽 끝에 비워 둘 폭
    var room: CGFloat = 0 { didSet { if room != oldValue { needsDisplay = true } } }

    init(page: Int?, _ plain: String?, was: String, now: String, isQuiet: Bool) {
        let one = { (text: String) in text.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces) }
        // 띄어쓰기만 바꾼 것은 보일 글이 없다.
        let (plain, was, now) = (one(plain ?? ""), one(was), one(now))
        let quiet = Palette.secondaryText
        parts = [(plain, quiet), (was.isEmpty ? "" : "− \(was)", isQuiet ? quiet : Palette.removed), (now.isEmpty ? "" : "+ \(now)", isQuiet ? quiet : Palette.added)].filter { !$0.0.isEmpty }
        self.page = page.map { "\($0)쪽" }
        spoken = plain.isEmpty ? [was.isEmpty ? nil : "이전: \(was)", now.isEmpty ? nil : "지금: \(now)"].compactMap { $0 }.joined(separator: ", ") : plain
        text = parts.map(\.text).joined(separator: "\n")
        super.init(frame: .zero)
        setContentHuggingPriority(.required, for: .vertical)
        setContentCompressionResistancePriority(.required, for: .vertical)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: 14) }

    /// 몫을 나눈 폭들
    static func shares(_ widths: [CGFloat], in whole: CGFloat) -> [CGFloat] {
        guard widths.count == 2, widths[0] + widths[1] > whole else { return widths.map { min($0, whole) } }
        let half = whole / 2
        return widths[0] < half ? [widths[0], whole - widths[0]] : widths[1] < half ? [whole - widths[1], widths[1]] : [half, half]
    }

    override func draw(_ dirtyRect: NSRect) {
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        let string = { (text: String, color: NSColor) in NSAttributedString(string: text, attributes: [.font: Typeface.label, .foregroundColor: color, .paragraphStyle: style]) }
        var x: CGFloat = 0
        func put(_ own: NSAttributedString, _ width: CGFloat) {
            own.draw(with: CGRect(x: x, y: 0, width: width, height: bounds.height), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
            x += width
        }
        if let page {
            let own = string(page + (parts.isEmpty ? "" : " · "), Palette.secondaryText)
            put(own, own.size().width.rounded(.up))
        }
        let all = parts.map { string($0.text, $0.color) }
        let gap: CGFloat = 6
        let widths = Self.shares(all.map { $0.size().width.rounded(.up) }, in: max(0, bounds.width - x - room - (all.count > 1 ? gap : 0)))
        for (own, width) in zip(all, widths) { put(own, width); x += gap }
    }
}

/// 누르면 일을 하는 메뉴 항목
@MainActor
final class ActItem: NSMenuItem {
    private let act: () -> Void
    init(_ title: String, _ act: @escaping () -> Void) {
        self.act = act
        super.init(title: title, action: #selector(press), keyEquivalent: "")
        target = self
    }

    @available(*, unavailable)
    required init(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }
    @objc private func press() { act() }
}
