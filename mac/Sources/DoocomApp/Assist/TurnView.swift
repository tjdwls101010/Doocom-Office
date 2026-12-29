import AppKit
import DesignSystem
import DoocomKit

/// 부탁 하나와 그 답
@MainActor
final class TurnView: NSStackView {
    private var turn: AssistTurn?
    private let bubble = Plate()
    private let asked = Label("", Typeface.reading, Palette.text, wraps: true)
    private let chips = Wrapping()
    private var held: (kept: Set<Int>, dropped: Set<Int>) = ([], [])
    /// 앞에서 붙인 자료를 놓았다는 말. AI가 "그 그림"을 찾지 못하는 까닭이라 사라지지 않는다.
    private let shed = Label("", Typeface.label, Palette.secondaryText, wraps: true)
    private let joined = Label("", Typeface.label, Palette.secondaryText, wraps: true)
    /// 조각이 없으면 글이 위로 붙는다.
    private lazy var below = asked.topAnchor.constraint(equalTo: chips.bottomAnchor, constant: 1)
    private let working = WorkingLine()
    private let workingRow: NSStackView
    /// 추론. 일하는 동안에는 일하는 줄의 끝에서, 끝난 뒤에는 답 위의 한 줄에서 펼친다. 펼쳐 둔 것은 답이 끝나도 접지 않는다.
    private let thought = ThoughtView()
    private lazy var peek = ThoughtView.button { [weak self] in self?.toggleThought() }
    private lazy var recall = ThoughtView.button { [weak self] in self?.toggleThought() }
    private var showsThought = false
    private let steps = StepList()
    private let answer = Prose.make()
    /// 문서가 그대로라는 사실. AI의 말과 다를 수 있어 그 위에 둔다.
    private let unchanged = Label(AssistTurn.unchanged, Typeface.label, Palette.secondaryText)
    private let facts = Label("", Typeface.body, Palette.secondaryText, wraps: true)
    private let factsLine: NSStackView
    /// AI가 읽은, 폴더의 파일들. 실제로 간 것만이다.
    private let read = ReadList()
    private let outdated = Prose.make()
    let card = ChangeCard()
    private let all: NSStackView
    private let trouble = TroubleView()
    private lazy var acceptAll = PillButton("모두 수락", isPrimary: true) { [weak self] in self?.onAcceptAll() }
    private lazy var revertAll = PillButton("모두 되돌리기") { [weak self] in self?.onRevertAll() }

    var onAcceptAll: () -> Void = {}
    var onRevertAll: () -> Void = {}
    var onRemedy: (AssistTrouble.Remedy) -> Void = { _ in }
    var onPlace: (String) -> Void = { _ in }
    /// 붙였던 자료를 이 대화에서 뺀다. 답하는 중이면 뺄 수 없다.
    var onDrop: (Int) -> Void = { _ in }
    var canDrop: () -> Bool = { true }
    /// 폴더의 목록을 띄운다.
    var onFolder: (Int, NSView) -> Void = { _, _ in }
    /// 추론을 펼치거나 접었다.
    var onThought: () -> Void = {}
    /// 답에 적힌 주소를 쪽 번호로
    var named: (String) -> String? = { _ in nil } { didSet { (answer.named, outdated.named) = (named, named) } }

    init() {
        let seal = NSImageView(image: Icon.symbol("checkmark.seal").image(points: 12) ?? NSImage())
        seal.contentTintColor = Palette.secondaryText
        seal.setAccessibilityElement(false)
        seal.setContentHuggingPriority(.required, for: .horizontal)
        factsLine = row([seal, facts], spacing: 6, align: .firstBaseline)
        all = row([], spacing: Space.small)
        workingRow = row([working], spacing: Space.small)
        super.init(frame: .zero)
        workingRow.addArrangedSubview(peek)
        working.setContentHuggingPriority(.init(1), for: .horizontal)
        (orientation, spacing, alignment) = (.vertical, 10, .leading)
        translatesAutoresizingMaskIntoConstraints = false
        all.setViews([acceptAll, revertAll], in: .leading)
        for own in [asked, facts, shed, joined] { own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal) }
        asked.isSelectable = true
        for own in [chips, asked] as [NSView] { own.translatesAutoresizingMaskIntoConstraints = false; bubble.addSubview(own) }
        let holder = NSView()
        holder.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(bubble)
        // 말풍선은 오른쪽에 붙고 글만큼만 넓다.
        let fits = bubble.widthAnchor.constraint(equalTo: asked.widthAnchor, constant: 28)
        fits.priority = .defaultHigh
        NSLayoutConstraint.activate([
            chips.topAnchor.constraint(equalTo: bubble.topAnchor, constant: 9), chips.leadingAnchor.constraint(equalTo: bubble.leadingAnchor, constant: 9), chips.trailingAnchor.constraint(equalTo: bubble.trailingAnchor, constant: -9),
            below, asked.leadingAnchor.constraint(equalTo: bubble.leadingAnchor, constant: 14), asked.trailingAnchor.constraint(lessThanOrEqualTo: bubble.trailingAnchor, constant: -14), asked.bottomAnchor.constraint(equalTo: bubble.bottomAnchor, constant: -10),
            bubble.topAnchor.constraint(equalTo: holder.topAnchor), bubble.bottomAnchor.constraint(equalTo: holder.bottomAnchor), bubble.trailingAnchor.constraint(equalTo: holder.trailingAnchor), bubble.leadingAnchor.constraint(greaterThanOrEqualTo: holder.leadingAnchor, constant: 36), fits,
        ])
        for own in [holder, shed, steps, workingRow, recall, thought, unchanged, answer, read, factsLine, outdated, card, all, trouble, joined] as [NSView] {
            addArrangedSubview(own)
            own.widthAnchor.constraint(equalTo: widthAnchor).isActive = own !== all && own !== recall
        }
        setCustomSpacing(Space.small, after: recall)
        setCustomSpacing(14, after: thought)
        setCustomSpacing(6, after: unchanged)
        setCustomSpacing(14, after: holder)
        setCustomSpacing(12, after: factsLine)
        setCustomSpacing(12, after: outdated)
        outdated.isQuiet = true
        for own in [answer, outdated] { own.onPlace = { [weak self] in self?.onPlace($0) } }
        trouble.onRemedy = { [weak self] in self?.onRemedy($0) }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// `spots`는 이 답이 가장 새것일 때만 있는, 아직 확인하지 않은 곳들이다.
    ///
    /// `kept`는 AI가 아직 부를 수 있는 자료, `dropped`는 빼거나 놓은 자료의 번호다.
    func update(_ turn: AssistTurn, spots: [ReviewSpot], opened: UInt64?, kept: Set<Int> = [], dropped: Set<Int> = []) {
        let isNew = self.turn == nil
        if turn.ask != self.turn?.ask { asked.tell(turn.ask) }
        let mine = Set(turn.files.map(\.id))
        let now = (kept: kept.intersection(mine), dropped: dropped.intersection(mine))
        if turn.chips != self.turn?.chips || turn.files != self.turn?.files || now != held {
            held = now
            below.constant = turn.chips.isEmpty ? 1 : 6
            // 뺄 때 누른 조각이 새것으로 바뀐다. 초점은 같은 자리에 남는다.
            let focused = chips.subviews.firstIndex { $0 === window?.firstResponder }
            chips.show(turn.chips.map { Assistant.isChoice($0) ? Chip($0, icon: .symbol("text.quote")) : file($0, turn.files) })
            if let focused, chips.subviews.indices.contains(focused) { window?.makeFirstResponder(chips.subviews[focused]) }
        }
        shed.isHidden = turn.shed.isEmpty
        if turn.shed != self.turn?.shed { shed.tell(turn.shed.isEmpty ? "" : "붙인 자료가 100MB를 넘어 오래된 자료를 제거했습니다: \(turn.shed.joined(separator: ", ")). 다시 사용하려면 다시 붙이세요.") }
        joined.isHidden = turn.joined == nil
        if turn.joined != self.turn?.joined { joined.tell(turn.joined ?? "") }
        let old = self.turn
        self.turn = turn
        bubble.superview?.isHidden = turn.isLeftover
        let isWorking = turn.state == .working
        let shows = turn.showsAnswer
        answer.isHidden = !shows
        answer.isQuiet = !turn.isFirm
        if shows { answer.show(turn.answer) }
        // 답하는 동안에는 몰랐던 곳을 끝나면 안다.
        if shows, old?.state != turn.state { answer.render() }
        // 숨는 단추에 있던 초점은 시스템이 다른 데로 옮긴다. 숨기기 전에 봐 둔다.
        let hadFocus = window?.firstResponder === peek
        // 일하는 동안 이것들은 늘 같은 자리에 있고 오는 말은 그 아래에 보인다. 말과 도구가 번갈아 올 때 드나들면 읽던 곳이 튄다.
        workingRow.isHidden = !isWorking
        (working.text, working.since) = (turn.step ?? Assistant.thinking, turn.since)
        steps.isHidden = !isWorking || turn.done.isEmpty
        thought.isLive = isWorking
        if turn.thought != old?.thought { thought.show(turn.thought) }
        fitThought()
        // 답이 끝나면 펼치는 단추의 자리가 바뀐다. 초점도 따라간다.
        if hadFocus, !recall.isHidden { window?.makeFirstResponder(recall) }
        steps.show(turn.done)
        let isUnchanged = turn.facts == AssistTurn.unchanged
        unchanged.isHidden = !isUnchanged
        if turn.facts != old?.facts { facts.tell(turn.facts ?? "") }
        read.show(turn.read)
        factsLine.isHidden = turn.facts == nil || isUnchanged
        outdated.isHidden = turn.outdated == nil
        if let own = turn.outdated { outdated.show(own.told) }
        card.isHidden = spots.isEmpty
        all.isHidden = spots.count < 2
        if !spots.isEmpty { card.update(spots, opened: opened) }
        switch turn.state {
        case .failed(let own): trouble.show(own)
        case .stopped: trouble.show(.stopped)
        default: trouble.show(nil)
        }
        if isNew { rise() }
    }

    /// 초점이 답 위의 '추론 보기'에 있는가
    var holdsThoughtFocus: Bool { !recall.isHidden && window?.firstResponder === recall }

    private func toggleThought() {
        showsThought.toggle()
        fitThought()
        onThought()
    }

    private func fitThought() {
        let (hasThought, isWorking) = (turn?.thought.contains { !$0.isWhitespace } == true, turn?.state == .working)
        (peek.isHidden, recall.isHidden, thought.isHidden) = (!hasThought, !hasThought || isWorking, !hasThought || !showsThought)
        for own in [peek, recall] { own.isUnfolded = showsThought }
    }

    /// 붙인 파일. 어디 있던 것인지 알면 누를 수 있고, 아직 이 대화에 있으면 뺄 수 있다.
    private func file(_ name: String, _ files: [Assistant.Sent]) -> Chip {
        guard let own = files.first(where: { $0.name == name }) else { return Chip(name, mark: FileMark.painter(nil, name: name)) }
        let mark = FileMark.painter(own.url, name: name)
        // 폴더는 Finder에서 보인다. 크게 볼 것이 없다.
        let see = { if own.isFolder { NSWorkspace.shared.activateFileViewerSelecting([own.url]) } else { Previewer.open([own.url], 0) } }
        // 붙여 넣은 화면 그림은 빼면서 지웠다. 누를 것이 없다.
        if held.dropped.contains(own.id) {
            let title = "\(name) · 제거됨"
            guard FileManager.default.fileExists(atPath: own.url.path) else { return Chip(title, mark: mark) }
            return Chip(title, mark: mark, onPress: { _ in see() })
        }
        guard held.kept.contains(own.id) else { return Chip(name, mark: mark, onPress: { _ in see() }) }
        return Chip(name, mark: mark, opensMenu: true, onPress: { [weak self] chip in
            let menu = NSMenu()
            if own.isFolder { menu.addItem(ClosureItem("파일 선택…") { self?.onFolder(own.id, chip) }) }
            menu.addItem(ClosureItem(own.isFolder ? "Finder에서 보기" : "확대하여 보기", act: see))
            let drop = ClosureItem("이 대화에서 제거", unavailable: self?.canDrop() == true ? nil : "답이 끝난 후 제거할 수 있습니다") { self?.onDrop(own.id) }
            let told = self?.canDrop() == true ? "이미 보낸 자료는 회수할 수 없으며, 앞의 답에 내용이 남아 있을 수 있습니다" : "답이 끝난 후 제거할 수 있습니다"
            if #available(macOS 14.4, *) { drop.subtitle = told } else { drop.toolTip = told }
            menu.addItem(drop)
            DocumentWindowController.popUp(menu, NSPoint(x: 0, y: chip.bounds.maxY + 4), chip)
        })
    }

    /// 문서가 바뀌면 쪽 번호가 달라질 수 있다.
    func renewPlaces() { for own in [answer, outdated] where own.source.contains("[s") && !own.isHidden { own.render() } }

    /// 보이는 답의 위끝. 창의 자리다.
    var answerTop: CGFloat? { answer.isHidden || window == nil ? nil : answer.convert(answer.bounds, to: nil).maxY }

    /// 답이 끝나면 그 위의 일하는 줄과 마친 일들이 사라진다. 읽던 글이 한 번에 튀지 않게 `top`에 있던 답을 제자리로 미끄러뜨린다.
    func glide(from top: CGFloat) {
        guard let now = answerTop, abs(now - top) > 1, window?.isVisible == true, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        answer.wantsLayer = true
        let move = CABasicAnimation(keyPath: "transform.translation.y")
        let isDown = answer.layer?.superlayer?.contentsAreFlipped() == true
        (move.fromValue, move.toValue, move.duration, move.timingFunction) = (isDown ? now - top : top - now, 0, 0.18, CAMediaTimingFunction(name: .easeOut))
        answer.layer?.add(move, forKey: "glide")
    }

    /// 새로 온 것은 6포인트 아래에서 떠오른다.
    private func rise() {
        guard window?.isVisible == true, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        wantsLayer = true
        let (move, fade) = (CABasicAnimation(keyPath: "transform.translation.y"), CABasicAnimation(keyPath: "opacity"))
        (move.fromValue, move.toValue, fade.fromValue, fade.toValue) = (6, 0, 0, 1)
        for own in [move, fade] {
            (own.duration, own.timingFunction) = (0.18, CAMediaTimingFunction(name: .easeOut))
            layer?.add(own, forKey: own.keyPath)
        }
    }
}

/// 마친 일들. 가장 새것 넷만 보이고 앞의 것은 수로 말한다. 답이 오면 사라진다.
@MainActor
final class StepList: NSStackView {
    private static let most = 4
    private var shown: [AssistTurn.Done] = []

    init() {
        super.init(frame: .zero)
        (orientation, spacing, alignment) = (.vertical, 5, .leading)
        translatesAutoresizingMaskIntoConstraints = false
        setAccessibilityLabel("완료된 작업")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func show(_ done: [AssistTurn.Done]) {
        guard done != shown else { return }
        shown = done
        arrangedSubviews.forEach { $0.removeFromSuperview() }
        let hidden = done.count - Self.most
        if hidden > 0 { add("앞의 \(hidden)단계", nil, isSaid: false) }
        for own in done.suffix(Self.most) { add(own.times > 1 ? "\(own.name) \(own.times)번" : own.name, own.isSaid ? "text.bubble" : "checkmark", isSaid: own.isSaid) }
    }

    private func add(_ text: String, _ symbol: String?, isSaid: Bool) {
        let mark = NSImageView(image: symbol.map { Icon.symbol($0).image(points: 9.5) } ?? NSImage())
        mark.contentTintColor = Palette.secondaryText
        // 눈으로는 그림으로 가른다. "모두 고쳤습니다"라는 말이 마친 일로 읽히면 안 된다.
        mark.setAccessibilityElement(isSaid)
        if isSaid { mark.setAccessibilityLabel("중간 응답") }
        mark.fixed(width: 16, height: 14)
        let label = Label(text, Typeface.body, Palette.secondaryText)
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        // 하던 말은 한 줄로 줄여진다. 전체는 도움말에 있다.
        label.toolTip = text
        let own = row([mark, label], spacing: 8)
        addArrangedSubview(own)
        own.widthAnchor.constraint(lessThanOrEqualTo: widthAnchor).isActive = true
    }
}

/// 막혔을 때의 말과 다음에 할 일 하나
@MainActor
final class TroubleView: NSStackView {
    private let told = Label("", Typeface.reading, Palette.text, wraps: true)
    private var shown: AssistTrouble?
    var onRemedy: (AssistTrouble.Remedy) -> Void = { _ in }

    init() {
        super.init(frame: .zero)
        (orientation, spacing, alignment) = (.vertical, 10, .leading)
        translatesAutoresizingMaskIntoConstraints = false
        told.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func show(_ own: AssistTrouble?) {
        isHidden = own == nil
        guard own != shown else { return }
        shown = own
        arrangedSubviews.forEach { $0.removeFromSuperview() }
        guard let own else { return }
        told.tell(own.told)
        addArrangedSubview(told)
        told.widthAnchor.constraint(equalTo: widthAnchor).isActive = true
        let press = { [weak self] (title: String, remedy: AssistTrouble.Remedy, isPrimary: Bool) -> NSView in PillButton(title, isPrimary: isPrimary) { self?.onRemedy(remedy) } }
        let again = { press("다시 시도", .again, false) }
        let buttons: [NSView] = switch own.remedy {
        case .again?: [again()]
        case .otherAgent?: [press("다른 AI로", .otherAgent, false), again()]
        case .checkLogin(let command)?: [press("로그인…", .checkLogin(command: command), true), again()]
        case .settings?: [press("설정 열기", .settings, false)]
        case .goTo(let place)?: [press("해당 위치 보기", .goTo(place), false), again()]
        case nil: []
        }
        if !buttons.isEmpty { addArrangedSubview(row(buttons, spacing: Space.small)) }
        let original = own.original.trimmingCharacters(in: .whitespacesAndNewlines)
        if !original.isEmpty {
            let detail = Label(String(original.prefix(600)), Typeface.label, Palette.secondaryText, wraps: true)
            (detail.isHidden, detail.isSelectable) = (true, true)
            detail.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            let more = ToolButton("AI 응답 보기", icon: nil, look: .menu) { button in
                detail.isHidden.toggle()
                button.show(detail.isHidden ? .off : .on)
            }
            (more.opensMenu, more.opensOnPress, more.takesFocus) = (true, false, true)
            addArrangedSubview(more)
            addArrangedSubview(detail)
            detail.widthAnchor.constraint(equalTo: widthAnchor).isActive = true
        }
    }
}

/// '읽은 파일 3개'. 누르면 이름이 펼쳐진다.
@MainActor
final class ReadList: NSStackView {
    private var files: [String] = []
    private var isOpen = false
    private let names = Label("", Typeface.label, Palette.secondaryText, wraps: true)

    init() {
        super.init(frame: .zero)
        (orientation, spacing, alignment, isHidden) = (.vertical, 2, .leading, true)
        translatesAutoresizingMaskIntoConstraints = false
        names.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func show(_ files: [String]) {
        guard files != self.files else { return }
        self.files = files
        isHidden = files.isEmpty
        names.stringValue = files.joined(separator: "\n")
        fill()
    }

    private func fill() {
        // 단추의 이름은 바꿀 수 없어 새로 만든다. 거기 있던 초점은 새것으로 간다.
        let hadFocus = arrangedSubviews.first.map { $0 === window?.firstResponder } ?? false
        let button = ToolButton("읽은 파일 \(files.count.formatted())개", icon: nil, look: .menu) { [weak self] _ in
            self?.isOpen.toggle()
            self?.fill()
        }
        (button.opensMenu, button.opensOnPress, button.takesFocus) = (true, false, true)
        button.isUnfolded = isOpen
        button.cell?.setAccessibilityExpanded(isOpen)
        setViews([button] + (isOpen ? [names] : []), in: .leading)
        if isOpen { names.widthAnchor.constraint(equalTo: widthAnchor).isActive = true }
        if hadFocus { window?.makeFirstResponder(button) }
        superview.map { FocusOrder.link($0) }
    }
}
