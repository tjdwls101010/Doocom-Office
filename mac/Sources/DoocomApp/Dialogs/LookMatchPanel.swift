import AppKit
import DesignSystem
import DoocomKit

/// 서식 맞추기. 본문 옆에 떠 있는 동안 본문을 보고 고칠 수 있고, 다른 대화상자를 열어도 그대로 있다.
@MainActor
final class LookMatchPanel {
    private unowned let owner: DocumentWindowController
    private let panel: LivePanel
    let view: LookMatchView

    init(for owner: DocumentWindowController) {
        self.owner = owner
        view = LookMatchView(fonts: owner.fonts)
        panel = LivePanel(view, title: "서식 맞추기")
        panel.page = owner.pageView
        panel.autorecalculatesKeyViewLoop = false
        panel.onClose = { [weak self] in self?.close() }
        view.onClose = { [weak self] in self?.close() }
        view.onGo = { [weak self] in self?.go(to: $0) }
        view.isTrying = { [weak owner] in owner?.trying != nil }
        // 모양 창이 입혀 보는 동안의 문서는 문서의 것이 아니다.
        view.read = { [weak owner] gaps in owner.flatMap { $0.trying == nil ? $0.session.alikeAnswer(gaps: gaps) : nil } }
        view.onMatch = { [weak self] in self?.match($0) }
        view.renew()
        panel.initialFirstResponder = view.first
    }

    var floating: LivePanel? { panel }

    func open() {
        guard let window = owner.window, window.isVisible, panel.parent == nil else { return comeForward() }
        let screens = ([window.screen ?? NSScreen.main].compactMap { $0 } + NSScreen.screens).map(\.visibleFrame)
        panel.setFrameOrigin(LivePanel.place(panel.frame.size, beside: owner.pageView.workOnScreen, on: screens))
        window.addChildWindow(panel, ordered: .above)
        panel.makeKeyAndOrderFront(nil)
    }

    private func comeForward() { if panel.parent != nil { panel.makeKeyAndOrderFront(nil) } }

    func close() {
        NSObject.cancelPreviousPerformRequests(withTarget: view)
        owner.looks = nil
        owner.window?.removeChildWindow(panel)
        panel.orderOut(nil)
        owner.returnToDocument()
    }

    /// 고른 문단을 본문에서 보인다. 이 판에 가리면 판의 위나 아래로 나오게 본문을 굴린다. 줄마다 판이 옮겨 다니면 누를 줄을 놓친다.
    private func go(to at: String) {
        let page = owner.pageView
        do { try owner.showParagraph(at) } catch { return view.tell(error.localizedDescription) }
        guard panel.isVisible, let scroll = page.enclosingScrollView, let window = owner.window else { return }
        let seen = window.convertToScreen(scroll.convert(scroll.bounds, to: nil))
        page.scroll(by: LookMatchPanel.shift(for: page.workOnScreen, under: panel.frame, in: seen))
    }

    /// 가린 글이 드러나게 본문을 위로 올릴 만큼(음수면 내린다). 모두 화면의 좌표다.
    static func shift(for work: CGRect, under cover: CGRect, in seen: CGRect) -> CGFloat {
        guard !work.isNull, work.intersects(cover) else { return 0 }
        let gap: CGFloat = 12
        let (above, below) = (seen.maxY - cover.maxY, cover.minY - seen.minY)
        guard max(above, below) >= work.height + 2 * gap else { return 0 }
        return above >= below ? cover.maxY + gap - work.minY : cover.minY - gap - work.maxY
    }

    private func match(_ operation: EngineOperation) {
        let count = operation.params["paragraphs"]?.array?.count ?? 0
        let before = owner.session.pageCount
        do {
            try owner.change(operation, named: "서식 맞추기")
            let after = owner.session.pageCount
            view.tell("\(count)곳을 맞췄습니다" + (before == after ? "" : " · \(before)쪽 → \(after)쪽"))
        } catch {
            NSSound.beep()
            view.tell(error.localizedDescription)
        }
        view.renew()
    }
}

extension DocumentWindowController {
    func matchLooks() {
        if looks == nil { looks = LookMatchPanel(for: self) }
        looks?.open()
    }

    /// 문단을 통째로 골라 보인다.
    fileprivate func showParagraph(_ at: String) throws {
        try allowLooks()
        pageView.finishComposing()
        do { try session.select(from: at, to: at) } catch { throw EngineError(reason: "해당 위치를 찾을 수 없습니다. 이미 삭제되었을 수 있습니다") }
        session.selectInParagraph(NSRange(location: 0, length: session.paragraphText.utf16.count))
        leaveAllPages(restoring: false)
        pageView.refresh()
    }

    private func allowLooks() throws {
        if trying != nil { throw EngineError(reason: Need.trying) }
        if isCovered { throw EngineError(reason: "열려 있는 대화상자를 닫은 후 사용할 수 있습니다") }
    }

    fileprivate func change(_ operation: EngineOperation, named name: String) throws {
        try allowLooks()
        pageView.finishComposing()
        try session.run([operation], named: name)
        pageView.refresh(contentChanged: true)
    }
}

/// 왼쪽에서 묶음을 고르고, 오른쪽에서 맞출 모양을 고른 뒤 바꿀 곳을 체크한다.
@MainActor
final class LookMatchView: Surface {
    private(set) var match = LookMatch()
    private let fonts: FontCatalog
    private let (kins, looks, places) = (NamedList(), NamedList(), NamedList())
    private let summary = Label("", Typeface.body, Palette.secondaryText)
    private let note = Label("", Typeface.body, Palette.secondaryText)
    private let empty = Label("", Typeface.body, Palette.secondaryText, wraps: true)
    private lazy var all = CheckBox("바꿀 곳 모두") { [weak self] _ in self?.change { $0.toggleAll() } }
    private lazy var scope = TabStrip(["글자 모양", "문단 간격까지"], name: "맞출 항목") { [weak self] in self?.gaps = $0 == 1 }
    private lazy var apply = PushButton("맞추기", isPrimary: true, key: "\r") { [weak self] in self?.press() }
    private let ask = Label("", Typeface.body, Palette.secondaryText)
    private lazy var right = NSView()
    private let line = Hairline(vertical: true)
    private var gaps = false { didSet { if gaps != oldValue { renew() } } }
    /// 화면이 스스로 고르는 중이다. 사람이 고른 것이 아니다.
    private var isShowing = false

    /// 문서가 바뀌었는데 아직 다시 세지 않았다. 목록의 주소가 다른 문단을 가리킬 수 있다.
    private var isStale = false
    /// 다시 세기의 차례. 푸는 동안 문서가 또 바뀌었으면 버린다.
    private var turn = 0
    private let counted = Counted()
    /// 앞서 세는 데 걸린 시간
    private var cost: TimeInterval = 0

    /// 엔진의 답. 지금 셀 수 없으면 없다.
    var read: (_ gaps: Bool) -> String? = { _ in nil }
    var isTrying: () -> Bool = { false }
    var onGo: (String) -> Void = { _ in }
    var onMatch: (EngineOperation) -> Void = { _ in }
    var onClose: () -> Void = {}
    var first: NSView { kins }

    init(fonts: FontCatalog) {
        self.fonts = fonts
        super.init(Palette.panel)
        setFrameSize(NSSize(width: 640, height: 480))
        let title = Label("서식 맞추기", Typeface.title)
        let close = PushButton("닫기") { [weak self] in self?.onClose() }
        for (table, name, height) in [(kins, "묶음", 34), (looks, "맞출 모양", 36), (places, "바꿀 곳", 28)] as [(NamedList, String, CGFloat)] {
            (table.dataSource, table.delegate, table.rowHeight) = (self, self, height)
            table.setAccessibilityLabel(name)
            // 목록은 Return을 두 번 누르기로 본다. 여기서는 어느 목록에 있든 맞추기 단추다.
            table.onKey = { [weak self] event in
                guard [0x24, 0x4C].contains(event.keyCode) else { return false }
                self?.press()
                return true
            }
        }
        looks.allowsEmptySelection = true
        places.allowsEmptySelection = true
        places.onPick = { [weak self] in self?.toggle($0) }
        let onReturn = places.onKey
        places.onKey = { [weak self] event in
            guard let self, event.keyCode == 0x31, places.selectedRow >= 0 else { return onReturn(event) }
            toggle(places.selectedRow)
            return true
        }
        let (kinScroll, lookScroll, placeScroll) = (kins.inScroll(), looks.inScroll(), places.inScroll())
        let bar = Hairline()
        for view in [ask, lookScroll, all, placeScroll] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            right.addSubview(view)
        }
        for view in [title, summary, kinScroll, line, right, empty, bar, scope, note, close, apply] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        note.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        lookHeight = lookScroll.heightAnchor.constraint(equalToConstant: 36)
        NSLayoutConstraint.activate([
            title.topAnchor.constraint(equalTo: topAnchor, constant: 18), title.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.huge),
            summary.topAnchor.constraint(equalTo: title.bottomAnchor, constant: Space.tiny), summary.leadingAnchor.constraint(equalTo: title.leadingAnchor),
            kinScroll.topAnchor.constraint(equalTo: summary.bottomAnchor, constant: Space.medium), kinScroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.medium), kinScroll.widthAnchor.constraint(equalToConstant: 188), kinScroll.bottomAnchor.constraint(equalTo: bar.topAnchor),
            line.leadingAnchor.constraint(equalTo: kinScroll.trailingAnchor, constant: Space.small), line.topAnchor.constraint(equalTo: kinScroll.topAnchor), line.bottomAnchor.constraint(equalTo: bar.topAnchor),
            right.leadingAnchor.constraint(equalTo: line.trailingAnchor, constant: Space.small), right.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.medium), right.topAnchor.constraint(equalTo: kinScroll.topAnchor), right.bottomAnchor.constraint(equalTo: bar.topAnchor),
            ask.topAnchor.constraint(equalTo: right.topAnchor, constant: Space.tiny), ask.leadingAnchor.constraint(equalTo: right.leadingAnchor, constant: Space.large),
            lookScroll.topAnchor.constraint(equalTo: ask.bottomAnchor, constant: Space.tiny), lookScroll.leadingAnchor.constraint(equalTo: right.leadingAnchor), lookScroll.trailingAnchor.constraint(equalTo: right.trailingAnchor), lookHeight!,
            all.topAnchor.constraint(equalTo: lookScroll.bottomAnchor, constant: Space.medium), all.leadingAnchor.constraint(equalTo: ask.leadingAnchor),
            placeScroll.topAnchor.constraint(equalTo: all.bottomAnchor, constant: Space.tiny), placeScroll.leadingAnchor.constraint(equalTo: right.leadingAnchor), placeScroll.trailingAnchor.constraint(equalTo: right.trailingAnchor), placeScroll.bottomAnchor.constraint(equalTo: right.bottomAnchor),
            empty.topAnchor.constraint(equalTo: kinScroll.topAnchor, constant: Space.small), empty.leadingAnchor.constraint(equalTo: title.leadingAnchor), empty.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.huge),
            bar.leadingAnchor.constraint(equalTo: leadingAnchor), bar.trailingAnchor.constraint(equalTo: trailingAnchor), bar.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -56),
            scope.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.huge), scope.centerYAnchor.constraint(equalTo: apply.centerYAnchor),
            note.leadingAnchor.constraint(equalTo: scope.trailingAnchor, constant: Space.medium), note.trailingAnchor.constraint(lessThanOrEqualTo: close.leadingAnchor, constant: -Space.small), note.centerYAnchor.constraint(equalTo: apply.centerYAnchor),
            apply.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.huge), apply.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Space.large),
            close.trailingAnchor.constraint(equalTo: apply.leadingAnchor, constant: -Space.small), close.centerYAnchor.constraint(equalTo: apply.centerYAnchor),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("서식 맞추기")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private var lookHeight: NSLayoutConstraint?

    // MARK: 문서에서 다시 세기

    /// 문서가 바뀌었다. 손이 쉴 때 다시 센다. 세는 데 오래 걸린 문서에서는 더 기다린다.
    func documentChanged() {
        forgetPending()
        isStale = true
        perform(#selector(renewLater), with: nil, afterDelay: max(0.3, cost * 4), inModes: [.common])
    }

    private func forgetPending() {
        turn += 1
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(renewLater), object: nil)
    }

    @objc private func renewLater() {
        let began = ProcessInfo.processInfo.systemUptime
        guard let answer = read(gaps) else { return }
        cost = ProcessInfo.processInfo.systemUptime - began
        let (mine, counted) = (turn, counted)
        counted.hear = { [weak self] all, turn in
            guard let self, self.turn == turn else { return }
            // 맞췄다는 말은 그 뒤에 문서가 바뀌면 낡은 말이다.
            note.stringValue = ""
            take(all)
        }
        DispatchQueue.global(qos: .userInitiated).async {
            let all = Alike.all(in: answer)
            RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated { counted.hear(all, mine) } }
        }
    }

    /// 지금 다시 센다.
    func renew() {
        forgetPending()
        guard let answer = read(gaps) else { return isStale = true }
        take(Alike.all(in: answer))
    }

    private func take(_ all: [Alike]) {
        isStale = false
        change { $0.renew(all) }
    }

    func tell(_ text: String) {
        note.stringValue = text
        note.toolTip = text
        Announcer.say(text, from: self)
    }

    private func change(_ work: (inout LookMatch) -> Void) {
        let old = match
        work(&match)
        show(old)
    }

    private func toggle(_ row: Int) {
        guard match.candidates.indices.contains(row) else { return }
        let at = match.candidates[row].paragraph.at
        change { $0.toggle(at) }
        Announcer.say("\(match.marked.contains(at) ? "체크함" : "체크 풂"), 모두 \(match.marked.count)곳", from: self)
    }

    private static let recounted = "본문이 변경되어 목록을 다시 만들었습니다. 선택한 항목을 확인하세요"

    private func press() {
        guard let operation = match.operation(gaps: gaps) else { return NSSound.beep() }
        if isStale, !isTrying() {
            renew()
            guard match.operation(gaps: gaps) == operation else {
                NSSound.beep()
                return tell(Self.recounted)
            }
        }
        onMatch(operation)
    }

    private func go(_ row: Int) {
        guard match.candidates.indices.contains(row) else { return }
        let own = match.candidates[row].paragraph
        if isStale, !isTrying() {
            renew()
            guard match.candidates.contains(where: { $0.paragraph.at == own.at && $0.paragraph.words == own.words }) else { return tell(Self.recounted) }
        }
        onGo(own.at)
    }

    /// 바뀐 만큼만 다시 그린다. 고를 때마다 목록을 새로 만들면 굴려 둔 자리와 초점을 잃는다.
    private func show(_ old: LookMatch) {
        isShowing = true
        defer { isShowing = false }
        if old.kins != match.kins {
            kins.names = match.kins.map(LookMatch.name)
            kins.reloadData()
        }
        let selected = { (table: NSTableView, row: Int?) in
            guard let row else { return table.deselectAll(nil) }
            if table.selectedRow != row { table.selectRowIndexes([row], byExtendingSelection: false); table.scrollRowToVisible(row) }
        }
        kins.allowsEmptySelection = match.chosen == nil
        selected(kins, match.chosen)
        if old.kin != match.kin || old.base != match.base {
            looks.names = match.kin?.looks.map { LookMatch.shown($0.paragraphs.first?.text ?? "") } ?? []
            looks.reloadData()
            selected(looks, match.base)
            places.names = match.candidates.map { LookMatch.shown($0.paragraph.text) }
            places.reloadData()
        } else if old.marked != match.marked {
            places.reloadData(forRowIndexes: IndexSet(integersIn: 0..<places.numberOfRows), columnIndexes: [0])
        }
        // 다섯 가지까지는 다 보이고, 더 많으면 굴려 본다.
        lookHeight?.constant = CGFloat(min(max(1, match.kin?.looks.count ?? 1), 5)) * looks.rowHeight
        summary.stringValue = match.kins.isEmpty ? "" : match.summary
        empty.isHidden = !match.kins.isEmpty
        empty.stringValue = "글이 있는 문단이 아직 없습니다."
        for view in [kins.enclosingScrollView, line] { view?.isHidden = match.kins.isEmpty }
        // 고른 묶음이 없으면 물을 것도 없다.
        right.isHidden = match.kin == nil
        // 모양이 하나면 맞출 것이 없다. 물으면 할 일이 남은 것으로 보인다.
        let isEven = (match.kin?.looks.count ?? 0) < 2
        ask.stringValue = isEven ? "이 묶음은 모양이 모두 같습니다" : "어느 모양으로 맞출까요?"
        all.isHidden = isEven
        all.isEnabled = !match.candidates.isEmpty
        all.show(match.marksAll ? true : match.marked.isEmpty ? false : nil)
        apply.title = match.action
        apply.isEnabled = !match.marked.isEmpty
        apply.invalidateIntrinsicContentSize()
        apply.needsDisplay = true
        FocusOrder.link(self)
    }

    override func cancelOperation(_ sender: Any?) { onClose() }
    override func keyDown(with event: NSEvent) { if event.keyCode == 0x35 { onClose() } else { super.keyDown(with: event) } }
}

extension LookMatchView: NSTableViewDataSource, NSTableViewDelegate {
    func numberOfRows(in table: NSTableView) -> Int { table === kins ? match.kins.count : table === looks ? match.kin?.looks.count ?? 0 : match.candidates.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow() }

    func tableViewSelectionDidChange(_ notification: Notification) {
        guard !isShowing, let table = notification.object as? NSTableView, table.selectedRow >= 0 else { return }
        if table === kins { change { $0.choose(table.selectedRow) } } else if table === looks { change { $0.setBase(table.selectedRow) } } else { go(table.selectedRow) }
    }

    func tableView(_ table: NSTableView, viewFor column: NSTableColumn?, row index: Int) -> NSView? {
        let side = { (text: String, width: CGFloat) in
            let own = Label(text, Typeface.label, Palette.secondaryText)
            own.alignment = .right
            own.fixed(width: width)
            return own
        }
        let line: NSStackView
        if table === kins {
            let kin = match.kins[index]
            let count = kin.looks.reduce(0) { $0 + $1.paragraphs.count }
            line = row([Label(LookMatch.name(kin)), spacer(), Label(kin.looks.count > 1 ? "\(kin.looks.count)가지" : "\(count)곳", Typeface.label, kin.looks.count > 1 ? Palette.text : Palette.secondaryText)])
        } else if table === looks, let kin = match.kin {
            let look = kin.looks[index]
            let dot = kin.looks.count > 1 ? [RadioDot(isOn: match.base == index)] : []
            line = row(dot + [sample(look), spacer(), Label(LookMatch.told(look, in: kin)), side("\(look.paragraphs.count)곳", 44)])
            line.setAccessibilityLabel("\(LookMatch.told(look, in: kin)), \(look.paragraphs.count)곳")
        } else if let kin = match.kin {
            let (look, paragraph) = match.candidates[index]
            let mark = CheckBox("") { [weak self] _ in self?.toggle(index) }
            mark.show(match.marked.contains(paragraph.at))
            let shown = LookMatch.shown(paragraph.text)
            mark.setAccessibilityLabel(shown)
            let text = Label(shown)
            text.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            line = row([mark, text, spacer(), Label(LookMatch.told(look, in: kin), Typeface.label, Palette.secondaryText), side(paragraph.page.map { "\($0)쪽" } ?? "", 40)])
        } else { return nil }
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.large)
        return line
    }

    /// 그 모양으로 적은 글의 앞부분. 크기는 줄에 들어가는 만큼만 따라간다.
    private func sample(_ look: Alike.Look) -> NSView {
        let text = LookMatch.shown(look.paragraphs.first?.text ?? "")
        let bold = look.char["bold"]?.bool == true
        let points = look.char["size"]?.string.flatMap { Double($0.dropLast(2)) } ?? 10
        var own = fonts.look(look.char["font"]?.string ?? look.char["font"]?["hangul"]?.string ?? "", for: text, bold: bold, size: min(17, max(9, points)))
        let color = look.char["color"]?.string.flatMap { NSColor(hex: $0) } ?? .black
        own[.foregroundColor] = color
        let label = Label("")
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        own[.paragraphStyle] = style
        label.attributedStringValue = NSAttributedString(string: text, attributes: own)
        return Scrap(label, for: color)
    }
}

/// 다른 스레드에서 푼 것을 받는 곳. 뷰를 다른 스레드로 넘기지 않으려고 따로 둔다.
@MainActor
private final class Counted {
    var hear: ([Alike], _ turn: Int) -> Void = { _, _ in }
}

/// 보기 글이 놓이는 종이 조각. 문서의 색은 종이에서 보던 색이라 앱의 바탕에 두면 남색이나 흰 글자가 묻힌다. 흰 글자는 짙은 칸에 놓이던 것이다.
@MainActor
private final class Scrap: NSView {
    private let isPale: Bool

    init(_ label: Label, for color: NSColor) {
        let own = color.usingColorSpace(.sRGB) ?? .black
        isPale = 0.2126 * own.redComponent + 0.7152 * own.greenComponent + 0.0722 * own.blueComponent > 0.7
        super.init(frame: .zero)
        label.translatesAutoresizingMaskIntoConstraints = false
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        addSubview(label)
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6), label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
            label.centerYAnchor.constraint(equalTo: centerYAnchor), heightAnchor.constraint(equalToConstant: 26),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func draw(_ dirtyRect: NSRect) {
        NSColor(white: isPale ? 0.25 : 1, alpha: 1).setFill()
        NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill()
    }
}

/// 하나만 고르는 표시
@MainActor
private final class RadioDot: NSView, ShowsAccent {
    private let isOn: Bool

    init(isOn: Bool) {
        self.isOn = isOn
        super.init(frame: .zero)
        fixed(width: 14, height: 14)
        setAccessibilityElement(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(ovalIn: bounds.insetBy(dx: 0.5, dy: 0.5))
        (isOn ? accents.fill : Palette.field).setFill()
        shape.fill()
        guard isOn else { Palette.checkBorder.setStroke(); return shape.stroke() }
        accents.on.setFill()
        NSBezierPath(ovalIn: bounds.insetBy(dx: 4.5, dy: 4.5)).fill()
    }
}
