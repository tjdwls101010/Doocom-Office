import AppKit
import DesignSystem
import DoocomKit
import UniformTypeIdentifiers

/// 오른쪽의 두컴 AI. 대화와 고친 곳의 카드와 부탁을 적는 칸이 있다.
@MainActor
final class AssistPanel: Surface {
    static let width: CGFloat = 340
    private static let margin: CGFloat = 16

    let assistant: Assistant
    private let center: AssistCenter
    private let preferences: Preferences
    let composer = Composer()
    private let scroll = NSScrollView()
    private let list = NSStackView()
    private var turns: [Int: TurnView] = [:]
    private let start = NSStackView()
    private var ideas: [AssistIdea] = []
    private let setup = SetupCard()
    /// 낮은 창에서는 연결을 고르는 카드가 다 들어가지 않는다.
    private let setupScroll = NSScrollView()
    private let lock = LockCard()
    private lazy var past = ToolButton("지난 대화", icon: .symbol("clock.arrow.circlepath")) { [weak self] in self?.openPast($0) }
    /// 지난 대화의 목록이 떠 있으면 그 창과 목록
    private var browsing: (popover: NSPopover, list: RecordList)?
    /// 목록을 닫은 누름. 단추를 다시 누르면 먼저 닫히고, 같은 누름이 단추에 닿아 또 연다.
    private var closing: TimeInterval?
    private lazy var fresh = ToolButton("새 대화", icon: .symbol("square.and.pencil")) { [weak self] _ in self?.startFresh() }
    private lazy var more = ToolButton("더 보기", icon: .symbol("ellipsis")) { [weak self] in self?.openMore($0) }
    private lazy var down = PillButton("맨 아래로", floats: true, height: 26) { [weak self] in self?.follow(true) }
    /// 새 글을 따라간다. 사람이 위로 올렸으면 멈춘다.
    private var follows = true

    /// 창이 좁아 본문 위에 겹쳐 떠 있다. 종이가 비치지 않게 불투명하게 칠한다.
    var isFloating = false { didSet { if isFloating != oldValue { needsDisplay = true; needsLayout = true } } }

    override func layout() {
        super.layout()
        wantsLayer = true
        guard let layer else { return }
        (layer.shadowOpacity, layer.shadowRadius, layer.shadowOffset) = (isFloating ? 0.28 : 0, 9, .zero)
        // 그림자는 본문 쪽으로만 진다. 위의 리본과 아래의 상태줄로 번지지 않게 왼쪽 끝에만 둔다.
        layer.shadowPath = CGPath(rect: CGRect(x: 0, y: 16, width: 24, height: max(0, bounds.height - 32)), transform: nil)
        fold()
        FocusOrder.link(self)
    }

    /// 자리가 모자라면 인사말부터, 다음으로 아래의 할 일부터 접는다. 두면 머리글과 겹친다.
    private func fold() {
        guard !start.isHidden, let hello = start.arrangedSubviews.first, !(hello is IdeaRow) else { return }
        let rows = start.arrangedSubviews.dropFirst()
        let room = scroll.frame.height - 8
        hello.isHidden = room < hello.fittingSize.height + IdeaRow.height * CGFloat(rows.count)
        for (index, own) in rows.enumerated() { own.isHidden = room < IdeaRow.height * CGFloat(index + 1) }
    }

    override func draw(_ dirtyRect: NSRect) {
        guard isFloating else { return super.draw(dirtyRect) }
        Palette.chrome.setFill()
        bounds.fill()
    }

    /// 본문의 이곳을 보인다.
    var onGo: (String, String) -> Void = { _, _ in }
    /// 고친 곳으로 가기 전에, 미뤄 둔 세기를 한다.
    var onRenew: () -> Void = {}
    var onReturn: () -> Void = {}
    var onSettings: () -> Void = {}
    /// 고른 것(글, 표, 없음)과, 채울 칸이 많은 문서인가
    var focus: () -> (AssistIdea.Focus, DocumentStage) = { (.none, .written) }

    init(assistant: Assistant, center: AssistCenter = .shared, preferences: Preferences) {
        (self.assistant, self.center, self.preferences) = (assistant, center, preferences)
        _ = AttachmentReader.foldersAreReady
        super.init(Palette.frame)
        fixed(width: Self.width)
        let title = Label("두컴 AI", Typeface.heading)
        for own in [past, fresh, more] { (own.toolTip, own.takesFocus) = (own.title, true) }
        (past.opensOnPress, more.opensOnPress) = (true, true)
        (list.orientation, list.spacing, list.alignment) = (.vertical, 26, .leading)
        let holder = Flipped()
        list.pin(to: holder, insets: NSEdgeInsets(top: 4, left: Self.margin, bottom: 18, right: Self.margin))
        (scroll.documentView, scroll.drawsBackground, scroll.hasVerticalScroller, scroll.autohidesScrollers) = (holder, false, true, true)
        holder.translatesAutoresizingMaskIntoConstraints = false
        (start.orientation, start.spacing, start.alignment) = (.vertical, 0, .leading)
        let setupHolder = Flipped()
        setup.pin(to: setupHolder, insets: NSEdgeInsets(top: 6, left: Self.margin, bottom: 12, right: Self.margin))
        setupHolder.translatesAutoresizingMaskIntoConstraints = false
        (setupScroll.documentView, setupScroll.drawsBackground, setupScroll.hasVerticalScroller, setupScroll.autohidesScrollers) = (setupHolder, false, true, true)
        // 자리를 차지하는 막대는 카드의 오른쪽만 좁힌다.
        for own in [scroll, setupScroll] { own.scrollerStyle = .overlay }
        // 넣는 차례가 Tab의 차례다. 화면처럼 머리의 단추, 대화, 입력칸이다.
        for view in [title, past, fresh, more, scroll, start, setupScroll, down, lock, composer] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            title.topAnchor.constraint(equalTo: topAnchor, constant: 15), title.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Self.margin),
            more.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10), more.centerYAnchor.constraint(equalTo: title.centerYAnchor),
            fresh.trailingAnchor.constraint(equalTo: more.leadingAnchor, constant: -4), fresh.centerYAnchor.constraint(equalTo: title.centerYAnchor),
            past.trailingAnchor.constraint(equalTo: fresh.leadingAnchor, constant: -4), past.centerYAnchor.constraint(equalTo: title.centerYAnchor),
            scroll.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 12), scroll.leadingAnchor.constraint(equalTo: leadingAnchor), scroll.trailingAnchor.constraint(equalTo: trailingAnchor), scroll.bottomAnchor.constraint(equalTo: composer.topAnchor, constant: -6),
            holder.topAnchor.constraint(equalTo: scroll.contentView.topAnchor), holder.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor), holder.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
            start.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10), start.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10), start.bottomAnchor.constraint(equalTo: composer.topAnchor, constant: -14),
            setupScroll.leadingAnchor.constraint(equalTo: leadingAnchor), setupScroll.trailingAnchor.constraint(equalTo: trailingAnchor), setupScroll.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 12), setupScroll.bottomAnchor.constraint(equalTo: bottomAnchor),
            setupHolder.topAnchor.constraint(equalTo: setupScroll.contentView.topAnchor), setupHolder.leadingAnchor.constraint(equalTo: setupScroll.contentView.leadingAnchor), setupHolder.widthAnchor.constraint(equalTo: setupScroll.contentView.widthAnchor),
            lock.leadingAnchor.constraint(equalTo: composer.leadingAnchor), lock.trailingAnchor.constraint(equalTo: composer.trailingAnchor), lock.bottomAnchor.constraint(equalTo: composer.topAnchor, constant: -8),
            down.centerXAnchor.constraint(equalTo: centerXAnchor), down.bottomAnchor.constraint(equalTo: composer.topAnchor, constant: -10),
            composer.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10), composer.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10), composer.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -10),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("두컴 AI")
        wire()
        assistant.onChange = { [weak self] in self?.update() }
        NotificationCenter.default.addObserver(self, selector: #selector(centerChanged), name: AssistCenter.changed, object: center)
        NotificationCenter.default.addObserver(self, selector: #selector(centerChanged), name: AssistRecords.changed, object: center.records)
        NotificationCenter.default.addObserver(self, selector: #selector(scrolled), name: NSView.boundsDidChangeNotification, object: scroll.contentView)
        scroll.contentView.postsBoundsChangedNotifications = true
        update()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private func wire() {
        composer.onSend = { [weak self] text in
            guard let self, self.assistant.send(text) else { return }
            self.composer.text = ""
            self.follow(true)
        }
        lock.onAnswer = { [weak self] isAllowed in
            guard let self else { return }
            let isFromTerminal = self.assistant.isTerminalAsking
            // 보내지 않기로 했으면 적은 글이 칸에 남는다. 그사이 새로 적던 것이 있으면 그것을 둔다.
            if !isAllowed, let text = self.assistant.asking, self.composer.text.isEmpty { self.composer.text = text }
            self.assistant.answerLock(isAllowed)
            // 본문을 쓰다가 답한 것이다. 쓰던 자리로 돌려준다.
            if isFromTerminal { return self.onReturn() }
            self.follow(true)
            self.takeFocus()
        }
        composer.onStop = { [weak self] in self?.assistant.stop() }
        composer.onEscape = { [weak self] in
            guard let self else { return }
            self.cancelOperation(nil)
        }
        composer.onUp = { [weak self] in
            // 자리가 모자라 접힌 할 일에는 가지 않는다.
            guard let last = self?.start.arrangedSubviews.last(where: { !$0.isHidden }) as? IdeaRow, self?.start.isHidden == false else { return false }
            return self?.window?.makeFirstResponder(last) ?? false
        }
        composer.onAttach = { [weak self] _ in self?.chooseFiles() }
        composer.onFiles = { [weak self] in self?.attach($0) }
        composer.onFolder = { [weak self] in self?.openFolder($0, from: $1) }
        composer.onPicture = { [weak self] in self?.attach(picture: $0) }
        registerForDraggedTypes([.fileURL])
        composer.onMode = { [weak self] in self?.openModes($0) }
        composer.onAgent = { [weak self] in self?.openAgents($0) }
        setup.onLogin = { [weak self] in self?.logIn($0) }
        setup.onRefresh = { [weak self] in self.map { $0.center.look(for: $0.preferences) } }
        setup.onSettings = { [weak self] in self?.onSettings() }
        setup.onChoose = { [weak self] kind in
            guard let self else { return }
            (self.preferences.assistAgent, self.preferences.assistIsReady) = (kind, true)
            self.update()
            self.takeFocus()
        }
    }

    // MARK: 그리기

    @objc private func centerChanged() { update() }

    /// 문서가 바뀐 뒤 손이 쉬었다.
    func renewPlaces() { turns.values.forEach { $0.renewPlaces() } }

    /// 고른 것이 바뀌었다. 조각과 할 일이 따라온다.
    func selectionChanged() { if !isHidden { update() } }

    /// 초점을 둘 곳이 아직 없어 기다린다. AI를 찾는 동안에는 적을 칸이 없다.
    private var isWaitingForFocus = false

    func update() {
        // 다시 그리면 초점이 있던 단추가 사라지거나 숨기도 한다. 그러면 창이 초점을 가져가고, 다음에 친 글이 본문에 들어간다.
        let held = FocusOrder.holds(self, in: window) ? window?.firstResponder as? NSView : nil
        draw()
        guard let held else { return }
        let isLost = !FocusOrder.holds(self, in: window) || held.isHiddenOrHasHiddenAncestor || !held.isDescendant(of: self) || (held as? NSControl)?.isEnabled == false
        // 카드의 줄은 다시 만든 뒤에 제 줄이 이어 받는다.
        let isMoved = window?.firstResponder is ChangeRow || turns.values.contains(where: \.holdsThoughtFocus)
        if isLost && !isMoved || isWaitingForFocus && !(composer.isHidden && setup.first == nil) { takeFocus() }
    }

    private func draw() {
        // 앱을 켜고 처음 열면 AI를 찾는 데 1~2초 걸린다. 그동안 입력칸이 없으면 바로 친 글과 붙인 그림이 문서에 들어간다.
        let awaited = assistant.agent == nil && center.found == nil ? preferences.assistAgent : nil
        let kind = assistant.agent?.kind ?? awaited
        let isReady = preferences.assistIsReady && kind != nil
        let isEmpty = assistant.turns.isEmpty
        setupScroll.isHidden = isReady || !isEmpty || assistant.isTerminalAsking
        if !setupScroll.isHidden { setup.update(center.found, isLooking: center.isLooking) }
        let isAsking = assistant.asking != nil && isReady || assistant.isTerminalAsking
        if isAsking { lock.update(assistant.isTerminalAsking ? nil : kind) }
        let wasAsking = !lock.isHidden
        lock.isHidden = !isAsking
        start.isHidden = !isReady || !isEmpty || isAsking
        scroll.isHidden = isEmpty
        composer.isHidden = !isReady && isEmpty
        (fresh.isEnabled, more.isEnabled) = (assistant.hasTalk, isReady || !isEmpty)
        // 목록이 떠 있는 동안 흐려지면, 마지막 것을 지운 뒤 무엇에서 펼친 창인지 알 수 없다.
        past.isEnabled = browsing != nil || assistant.hasOthers
        past.toolTip = past.isEnabled ? past.title : "보관한 지난 대화가 없습니다"
        browsing?.list.renew()
        if !start.isHidden { showIdeas() }
        showTurns()
        composer.update(
            Composer.Shown(sight: assistant.sight, document: assistant.host?.documentName ?? "이 문서", file: assistant.host?.documentFile, files: assistant.attached, reading: assistant.reading, mode: assistant.modeNow, agent: kind.map(agentName), kind: kind, isWorking: assistant.isWorking, blocked: awaited != nil ? "AI를 확인하는 중입니다" : kind == nil ? "사용할 수 있는 AI가 없습니다" : isAsking ? "위의 물음에 먼저 답하세요" : !assistant.reading.isEmpty ? "붙인 파일을 읽는 중입니다" : assistant.isOverfull ? "붙인 파일이 모두 100MB를 넘습니다. 일부를 제거하세요" : nil, placeholder: !assistant.hasTalk ? AssistIdea.placeholder(focus().1) : "추가로 요청할 내용을 입력하세요", canEdit: assistant.host?.session.state?.editable ?? true),
            dropSight: { [weak self] in self?.assistant.dropSight() }, seeDocument: { [weak self] in self?.assistant.seeDocument() }, detach: { [weak self] in self?.assistant.detach($0) }
        )
        FocusOrder.link(self)
        // 터미널이 묻게 한 것이면 사람은 본문에서 글을 치고 있을 수 있다. 초점을 가져가지 않는다.
        if isAsking, !wasAsking, !assistant.isTerminalAsking { window?.makeFirstResponder(lock.first) }
    }

    private func showIdeas() {
        let (focus, stage) = focus()
        let now = AssistIdea.ideas(focus, stage, canEdit: assistant.modeNow != .ask, hasPicture: assistant.attached.contains(where: \.isPicture))
        let recent = assistant.recent
        guard now != ideas || recent != offered || start.arrangedSubviews.isEmpty else { return }
        let isFirst = ideas.isEmpty
        (ideas, offered) = (now, recent)
        start.arrangedSubviews.forEach { $0.removeFromSuperview() }
        let hello = Label(AssistIdea.hello(focus, stage), Typeface.greeting, Palette.text, wraps: true)
        let head = NSView()
        hello.pin(to: head, insets: NSEdgeInsets(top: 0, left: 8, bottom: 14, right: 8))
        start.addArrangedSubview(head)
        if let recent {
            let row = rejoin(recent)
            row.onLeave = { [weak self] in self?.leave(row, $0) }
            start.addArrangedSubview(row)
            row.widthAnchor.constraint(equalTo: start.widthAnchor).isActive = true
            start.setCustomSpacing(Space.medium, after: row)
        }
        for (index, idea) in now.enumerated() {
            let row = IdeaRow(idea) { [weak self] in
                guard idea.isDraft else { _ = self?.assistant.send(idea.ask); return }
                self?.draft(idea.ask)
            }
            row.onLeave = { [weak self] in self?.leave(row, $0) }
            start.addArrangedSubview(row)
            row.widthAnchor.constraint(equalTo: start.widthAnchor).isActive = true
            needsLayout = true
            if isFirst { row.rise(after: 0.03 * Double(index)) }
        }
    }

    /// 권하고 있는, 이어 갈 대화
    private var offered: AssistRecord?

    /// 가장 최근의 지난 대화를 이어 가는 한 줄
    private func rejoin(_ record: AssistRecord) -> IdeaRow {
        IdeaRow(AssistIdea(icon: "clock.arrow.circlepath", title: record.title, ask: "이 문서의 지난 대화를 이어 갑니다"), detail: RecordRow.when(record.changed)) { [weak self] in _ = self?.resume(record) }
    }

    /// 화살표로 옆의 줄이나 입력칸에 간다.
    private func leave(_ row: IdeaRow, _ way: Int) {
        let rows = start.arrangedSubviews.compactMap { $0 as? IdeaRow }.filter { !$0.isHidden }
        guard let index = rows.firstIndex(of: row) else { return }
        window?.makeFirstResponder(rows.indices.contains(index + way) ? rows[index + way] : way > 0 ? composer.input : row)
    }

    /// 입력칸에 말을 넣고 그 끝에서 이어 쓰게 한다. 이미 적어 둔 글은 그 뒤에 남긴다. 다른 할 일이 넣은 말이면 바꾼다.
    private func draft(_ text: String) {
        let old = ideas.filter(\.isDraft).map(\.ask).first(where: composer.text.hasPrefix) ?? ""
        // 친 것처럼 넣어 ⌘Z가 이것부터 되돌리게 한다. 기록을 비우면 ⌘Z가 본문으로 넘어간다.
        composer.input.unmarkText()
        composer.input.insertText(text, replacementRange: NSRange(location: 0, length: old.utf16.count))
        window?.makeFirstResponder(composer.input)
        composer.input.setSelectedRange(NSRange(location: composer.text.utf16.count, length: 0))
        composer.input.scrollRangeToVisible(composer.input.selectedRange())
    }

    private func showTurns() {
        let ids = Set(assistant.turns.map(\.id))
        for (id, view) in turns where !ids.contains(id) {
            view.removeFromSuperview()
            turns[id] = nil
        }
        // 카드는 가장 새 답 하나에만 살아 있다. 앞의 답에서 남은 곳도 거기에 함께 있다.
        let spots = assistant.report.map(ReviewWords.ordered) ?? []
        let holder = assistant.turns.last { $0.state != .working }?.id
        // 방금 끝난 답을 읽고 있었으면 그 자리
        var ended: (view: TurnView, top: CGFloat)?
        if let last = assistant.turns.last, last.state != .working, settled?.id == last.id, settled?.isDone == false, let view = turns[last.id], let top = view.answerTop { ended = (view, top) }
        for turn in assistant.turns {
            let view = turns[turn.id] ?? make(turn)
            var own = turn
            if turn.id != holder || spots.isEmpty, turn.changed > 0, turn.state == .done { own.facts = [turn.facts, "고친 곳 \(turn.changed)"].compactMap { $0 }.joined(separator: " · ") }
            // 다시 하기는 마지막 부탁에만 있다. 앞의 답에서 누르면 다른 부탁을 다시 하게 된다.
            if turn.id != assistant.turns.last?.id {
                switch turn.state {
                case .stopped: own.state = .failed(AssistTrouble(AssistTrouble.stopped.told, nil))
                case .failed(var trouble): trouble.remedy = nil; own.state = .failed(trouble)
                default: break
                }
            }
            view.update(own, spots: turn.id == holder ? spots : [], opened: assistant.opened, kept: Set(assistant.kept.map(\.id)), dropped: assistant.dropped)
        }
        // 확인하지 않은 곳의 카드만 남은 것은 빈 대화다. 제안의 자리가 없으니 카드 아래에 한 줄만 둔다.
        let recent = assistant.turns.isEmpty ? nil : assistant.recent
        if recent != below?.record {
            below?.row.removeFromSuperview()
            below = recent.map { ($0, rejoin($0)) }
            if let row = below?.row {
                list.addArrangedSubview(row)
                row.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true
            }
        }
        settle()
        if let ended { layoutSubtreeIfNeeded(); ended.view.glide(from: ended.top) }
    }

    /// 카드 아래에 둔, 이어 갈 대화의 줄
    private var below: (record: AssistRecord, row: IdeaRow)?

    /// 마지막 답의 번호와, 다 답했는가
    private var settled: (id: Int, isDone: Bool)?

    /// 답하는 동안에는 새 글을 따라가고, 다 답하면 그 답의 첫머리를 보인다. 고친 곳이 많으면 끝을 따라가서는 AI의 말과 사실 줄이 위로 사라진다.
    private func settle() {
        guard let last = assistant.turns.last else { settled = nil; follows = true; return showDown() }
        let now = (last.id, last.state != .working)
        defer { settled = now }
        guard follows, settled.map({ $0 != now }) ?? true || !now.1 else { return showDown() }
        layoutSubtreeIfNeeded()
        guard now.1, let view = turns[last.id], view.frame.height > scroll.contentView.bounds.height - 24 else { return follow() }
        let height = scroll.contentView.bounds.height - 8
        view.scrollToVisible(CGRect(x: 0, y: view.isFlipped ? 0 : view.bounds.height - height, width: 1, height: height))
        showDown()
    }

    private func make(_ turn: AssistTurn) -> TurnView {
        let own = TurnView()
        turns[turn.id] = own
        list.addArrangedSubview(own)
        own.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true
        let id = turn.id
        let now = { [weak self] in self?.assistant.turns.first { $0.id == id } }
        own.onDrop = { [weak self] in self?.assistant.drop($0) }
        own.onFolder = { [weak self] in self?.openFolder($0, from: $1) }
        own.canDrop = { [weak self] in self?.assistant.isWorking == false }
        own.named = { [weak self] address in now().flatMap { self?.assistant.place(address, in: $0) }.map { $0.page.map { "\($0)쪽" } ?? "그곳" } }
        own.onPlace = { [weak self] address in
            guard let self, let turn = now() else { return }
            guard let place = self.assistant.place(address, in: turn) else {
                self.assistant.host?.say("답이 가리키는 위치가 이미 삭제되었습니다", isUrgent: false)
                return
            }
            self.onGo(place.at, place.at)
        }
        own.onAcceptAll = { [weak self] in self?.assistant.accept(nil) }
        own.onRevertAll = { [weak self] in self?.assistant.revert(nil) }
        own.card.onAccept = { [weak self] in self?.settle($0) { $0.accept([$1]) } }
        own.card.onRevert = { [weak self] in self?.settle($0) { $0.revert([$1]) } }
        own.card.onOpen = { [weak self] in self?.open($0) }
        own.card.onGo = { [weak self] in self?.onGo($0, $0) }
        own.onRemedy = { [weak self] in self?.remedy($0) }
        own.onThought = { [weak self] in
            guard let self else { return }
            // 앞의 답에서 펼쳤으면 누른 단추가 제자리에 있어야 한다.
            if self.assistant.turns.last?.id == id { self.settle() }
            // 펼친 글에도 Tab으로 들어간다.
            FocusOrder.link(self)
        }
        return own
    }

    /// 확인하거나 되돌린 다음 곳을 펼친다. 하나씩 이어서 볼 수 있다.
    private func settle(_ spot: ReviewSpot, _ act: (Assistant, ReviewSpot) -> Void) {
        let spots = assistant.report.map(ReviewWords.ordered) ?? []
        let next = spots.firstIndex { $0.id == spot.id }.flatMap { at in spots.indices.contains(at + 1) ? spots[at + 1] : at > 0 ? spots[at - 1] : nil }
        act(assistant, spot)
        if let next, assistant.report?.spots.contains(where: { $0.id == next.id }) == true { open(next) }
    }

    /// 카드의 줄을 펼치고 본문을 그곳으로 옮긴다.
    func open(_ spot: ReviewSpot?) {
        guard let old = spot else {
            assistant.opened = nil
            return assistant.onMarks()
        }
        // 카드의 주소는 마지막으로 센 때의 것이다. 앞에 줄이 늘었으면 다른 문단을 가리킨다.
        onRenew()
        guard let spot = assistant.report?.spots.first(where: { $0.ids.contains(old.id) }) else { return }
        assistant.opened = spot.id
        assistant.onMarks()
        let place = spot.written.first?.first ?? spot.cut.first ?? spot.at
        // 고르지 않고 커서만 옮긴다. 고르면 다음 부탁이 그 글만 고치는 것이 된다.
        onGo(place, place)
        show(spot.id)
    }

    /// 본문의 번호를 눌렀다. 카드의 그 줄을 펼쳐 보인다.
    func reveal(_ id: UInt64) {
        assistant.opened = id
        assistant.onMarks()
        show(id)
    }

    /// 카드의 이 줄이 보이게 대화를 굴린다.
    private func show(_ id: UInt64) {
        layoutSubtreeIfNeeded()
        guard let turn = assistant.turns.last(where: { $0.state != .working }), let row = turns[turn.id]?.card.row(id) else { return }
        row.scrollToVisible(row.bounds.insetBy(dx: 0, dy: -12))
    }

    private func remedy(_ own: AssistTrouble.Remedy) {
        switch own {
        case .again: assistant.again()
        case .otherAgent:
            // 다음으로 쓸 수 있는 것에게 바로 다시 보낸다.
            guard let now = assistant.agent, let other = center.ready.first(where: { $0.kind != now.kind }) else { return onSettings() }
            preferences.assistAgent = other.kind
            assistant.again()
        case .checkLogin(let command): center.logIn(command, for: preferences)
        case .settings: onSettings()
        case .goTo(let place): onGo(place, place)
        }
    }

    private func logIn(_ agent: AssistAgent) { center.logIn(agent.login, for: preferences) }

    // MARK: 따라가기

    @objc private func scrolled() {
        guard let document = scroll.documentView, !scroll.isHidden else { return }
        follows = scroll.contentView.bounds.maxY >= document.frame.height - 24
        showDown()
    }

    private func showDown() { down.isHidden = follows || scroll.isHidden }

    private func follow(_ now: Bool = false) {
        if now { follows = true }
        layoutSubtreeIfNeeded()
        guard let document = scroll.documentView else { return }
        scroll.contentView.scroll(to: CGPoint(x: 0, y: max(0, document.frame.height - scroll.contentView.bounds.height)))
        scroll.reflectScrolledClipView(scroll.contentView)
        showDown()
    }

    // MARK: 메뉴

    private func startFresh() {
        assistant.startFresh()
        takeFocus()
    }

    // MARK: 폴더

    /// 붙인 폴더의 목록을 띄운다. 보낸 뒤에도 끄고 켤 수 있고, 다음 요청부터 듣는다.
    private func openFolder(_ id: Int, from view: NSView) {
        guard let own = (assistant.attached + assistant.kept).first(where: { $0.id == id }), let folder = own.folder else { return }
        let card = FolderCard(folder)
        let popover = NSPopover()
        (popover.behavior, popover.animates) = (.transient, false)
        popover.contentViewController = NSViewController()
        popover.contentViewController?.view = card
        card.onChange = { [weak self] in self?.assistant.countFiles() }
        Self.pop(popover, view)
    }

    // MARK: 지난 대화

    /// 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var pop: (NSPopover, NSView) -> Void = { $0.show(relativeTo: $1.bounds, of: $1, preferredEdge: .maxY) }

    /// 지금 마우스를 누르고 있으면 그 누름의 때. 글쇠와 VoiceOver로 누를 때는 앞의 사건이 그대로 남아 있어 가릴 수 없고, 가릴 것도 없다.
    private static var press: TimeInterval? { NSApplication.shared.currentEvent.flatMap { $0.type == .leftMouseDown ? $0.timestamp : nil } }

    private func openPast(_ button: NSView) {
        // 떠 있을 때 단추를 다시 누르면 그 누름이 창을 닫고 여기에도 온다.
        if let closing, closing == Self.press { return }
        if let browsing { return browsing.popover.performClose(nil) }
        let own = RecordList(width: bounds.width - 20, tallest: max(220, scroll.frame.height * 0.6)) { [weak self] in self?.find($0) ?? [] }
        own.trouble = { [weak self] in self?.assistant.isWorking == true ? "답이 끝난 후 다른 대화를 열 수 있습니다" : nil }
        own.onOpen = { [weak self] in self?.open($0) }
        own.onDelete = { [weak self, weak own] in
            if self?.center.records.remove([$0.record.id]) == false { own?.tell("삭제할 수 없습니다. 대화는 그대로 있습니다") } else { own?.untell() }
        }
        finder.onReady = { [weak self] in self?.browsing?.list.renew(isReady: true) }
        own.isPartial = { [weak self] in self?.finder.isPartial == true }
        own.renew()
        finder.prepare(assistant.others)
        let popover = NSPopover()
        (popover.behavior, popover.delegate, popover.animates) = (.transient, self, false)
        popover.contentViewController = NSViewController()
        popover.contentViewController?.view = own
        own.onClose = { [weak popover] in popover?.performClose(nil) }
        browsing = (popover, own)
        Self.pop(popover, button)
        own.window?.makeFirstResponder(own.first)
    }

    private func find(_ query: String) -> [RecordHit] {
        let here = assistant.host?.documentFile.map(AssistRecords.path)
        return finder.find(query, in: assistant.others, here: here)
    }
    private let finder = RecordFinder()

    private func open(_ hit: RecordHit) {
        // 답하는 중에는 보기만 한다. 못 여는 까닭이 목록 위에 이미 보인다.
        guard !assistant.isWorking else { return NSSound.beep() }
        guard !hit.isHere else {
            if resume(hit.record) { browsing?.popover.performClose(nil) }
            return
        }
        guard let now = center.records[hit.record.id], let file = center.records.document(of: now) else { return browsing?.list.tell("문서를 찾을 수 없습니다. 삭제했거나 다른 위치로 이동했을 수 있습니다") ?? () }
        browsing?.popover.performClose(nil)
        onElsewhere(hit.record, file)
    }

    /// 다른 문서의 대화를 골랐다.
    var onElsewhere: (AssistRecord, URL) -> Void = { _, _ in }

    /// 지난 대화를 이어 간다. 지금 화면에만 있는 말이 사라지면 먼저 묻는다.
    @discardableResult
    func resume(_ record: AssistRecord) -> Bool {
        guard !assistant.isWorking, !assistant.hasUnkept || Self.askLosing() else { return false }
        // 묻는 사이에 답하기 시작했거나 그 대화를 지웠을 수 있다.
        guard !assistant.isWorking, let now = center.records[record.id] else { return false }
        assistant.resume(now)
        follow(true)
        takeFocus()
        return true
    }

    /// 시험은 창을 띄우지 않고 이것을 바꾼다. 옮기기로 했으면 참이다.
    static var askLosing: () -> Bool = {
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = ("지금 대화를 닫고 지난 대화를 열겠습니까?", "지금 대화는 보관하지 않아 이 윈도우에만 있습니다. 닫으면 되돌릴 수 없습니다.")
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "닫고 열기").hasDestructiveAction = true
        return alert.runModal() == .alertSecondButtonReturn
    }

    private func openMore(_ button: NSView) {
        let menu = NSMenu()
        menu.addItem(ClosureItem("이 대화 삭제", unavailable: assistant.hasTalk ? nil : "아직 대화가 없습니다") { [weak self] in
            self?.assistant.erase()
            self?.takeFocus()
        })
        menu.addItem(.separator())
        menu.addItem(ClosureItem("두컴 AI 설정…") { [weak self] in self?.onSettings() })
        DocumentWindowController.popUp(menu, NSPoint(x: 0, y: button.bounds.maxY + 4), button)
    }

    private func openModes(_ button: NSView) {
        guard assistant.host?.session.state?.editable != false else { return NSSound.beep() }
        let menu = NSMenu()
        for mode in Assistant.Mode.allCases {
            let item = ClosureItem(mode.name) { [weak self] in self?.assistant.mode = mode }
            item.state = mode == assistant.mode ? .on : .off
            item.image = NSImage(systemSymbolName: mode.icon, accessibilityDescription: nil)
            if #available(macOS 14.4, *) { item.subtitle = mode.told } else { item.toolTip = mode.told }
            menu.addItem(item)
        }
        DocumentWindowController.popUp(menu, NSPoint(x: 0, y: button.bounds.maxY + 4), button)
    }

    /// 회사와, 지금 답할 모델. 모델의 이름이 이미 회사를 말하면 한 번만 적는다: 'Claude · Opus 5.6', 'GPT-6.3-Astra'
    private func agentName(_ kind: String) -> String {
        let name = AssistCenter.name(kind)
        guard let model = center.agent(kind).flatMap({ center.choices($0, preferences).current.map(ModelChoices.title) }) else { return name }
        return model.hasPrefix(name) ? model : "\(name) · \(model)"
    }

    /// AI와 그 모델. 쓸 수 없는 것은 까닭과 함께 흐리게 보인다.
    private func openAgents(_ button: NSView) {
        let menu = NSMenu()
        for kind in AssistCenter.order {
            let own = center.agent(kind)
            let program = AssistCenter.companies[kind]?.program ?? kind
            let reason: String? = own?.program == nil ? "\(program) 설치되지 않음" : own?.status == .signedOut ? "\(program) 로그인되지 않음" : nil
            let item = ClosureItem(AssistCenter.name(kind) + (reason.map { " · \($0)" } ?? ""), unavailable: reason) { [weak self] in self?.preferences.assistAgent = kind }
            item.state = kind == assistant.agent?.kind ? .on : .off
            item.image = AgentMark.menuImage(kind)
            menu.addItem(item)
        }
        if let agent = assistant.agent {
            menu.addItem(.separator())
            let choices = NSMenu()
            let own = center.choices(agent, preferences)
            let usual = ClosureItem(own.usual) { [weak self] in self?.preferences.assistModels[agent.kind] = nil }
            usual.state = own.chosen == nil ? .on : .off
            choices.addItem(usual)
            let add = { [weak self] (model: AssistModel) in
                let item = ClosureItem(ModelChoices.title(model)) { self?.preferences.assistModels[agent.kind] = model.id }
                item.state = model.id == own.chosen ? .on : .off
                choices.addItem(item)
            }
            own.models.forEach(add)
            if !own.older.isEmpty {
                choices.addItem(.separator())
                choices.addItem(.sectionHeader(title: ModelChoices.oldGroup))
                own.older.forEach(add)
            }
            if let trouble = own.trouble { choices.addItem(ClosureItem(trouble, unavailable: trouble) {}) }
            let model = NSMenuItem(title: "\(AssistCenter.name(agent.kind))의 모델", action: nil, keyEquivalent: "")
            model.submenu = choices
            menu.addItem(model)
            if !own.efforts.isEmpty {
                let levels = NSMenu()
                for level in own.efforts {
                    let item = ClosureItem(ModelChoices.name(ofEffort: level)) { [weak self] in self?.preferences.assistEfforts[agent.kind] = level }
                    item.state = level == own.effort ? .on : .off
                    levels.addItem(item)
                }
                let effort = NSMenuItem(title: "추론 강도", action: nil, keyEquivalent: "")
                effort.submenu = levels
                menu.addItem(effort)
            }
        }
        menu.addItem(.separator())
        menu.addItem(ClosureItem("두컴 AI 설정…") { [weak self] in self?.onSettings() })
        // 펼친 메뉴는 바뀌지 않는다. 지금까지 안 것을 보이고, 새로 묻는 것은 다음에 열 때를 위한 것이다.
        center.refreshModels(for: preferences)
        DocumentWindowController.popUp(menu, NSPoint(x: 0, y: button.bounds.maxY + 4), button)
    }

    // MARK: 자료

    private func chooseFiles() {
        guard let window else { return }
        let panel = NSOpenPanel()
        (panel.allowsMultipleSelection, panel.canChooseDirectories, panel.prompt, panel.message) = (true, true, "붙이기", "두컴 AI에 붙일 파일이나 폴더를 선택하세요. 파일은 선택한 AI의 회사로 전송되고, 폴더는 파일 이름 목록만 먼저 전송됩니다.")
        panel.beginSheetModal(for: window) { [weak self] in if $0 == .OK { self?.attach(panel.urls) } }
    }

    private var reading: Task<Void, Never>?

    func attach(_ urls: [URL]) {
        // 고른 차례대로 붙인다. 나란히 읽으면 먼저 읽힌 것이 앞에 온다.
        let names = urls.map(\.lastPathComponent)
        assistant.startReading(names)
        let (before, talk) = (reading, assistant.talk)
        reading = Task {
            // 잇달아 붙이면 앞의 것부터 붙는다.
            await before?.value
            for (url, name) in zip(urls, names) {
                defer { assistant.finishReading(name) }
                do {
                    if AttachmentReader.isFolder(url) {
                        let own = try await Task.detached { try AssistFolder(opening: url) }.value
                        if assistant.talk == talk { assistant.attach(own, from: url.standardizedFileURL) } else { own.close() }
                        continue
                    }
                    let taken = assistant.names
                    let own = try await Task.detached { try AttachmentReader.read(url, taken: taken) }.value
                    assistant.attach(own.file, from: own.url, original: name)
                } catch {
                    // 붙여 넣은 그림이면 우리가 둔 사본이 남는다.
                    AttachmentReader.forget(url)
                    assistant.host?.say("\(url.lastPathComponent): \(error.localizedDescription)", isUrgent: true)
                }
            }
        }
    }

    /// 화면을 찍어 붙여 넣은 그림
    private func attach(picture: Data) {
        do { attach([try AttachmentReader.keep(picture, named: "\(assistant.namePasted()).png")]) } catch { assistant.host?.say(error.localizedDescription, isUrgent: true) }
    }

    // 판의 어디에 놓아도 붙는다. 그대로 두면 창이 받아 새 문서로 연다.
    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { composer.isHidden || Composer.Input.files(sender.draggingPasteboard).isEmpty ? [] : .copy }
    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        let files = Composer.Input.files(sender.draggingPasteboard)
        attach(files)
        return !files.isEmpty
    }

    // MARK: 초점

    func takeFocus() {
        FocusOrder.link(self)
        isWaitingForFocus = composer.isHidden && (setup.first == nil || center.isLooking)
        window?.makeFirstResponder(composer.isHidden ? setup.first ?? more : composer.input)
    }

    override func cancelOperation(_ sender: Any?) { if assistant.asking != nil || assistant.isTerminalAsking { lock.onAnswer(false) } else if assistant.isWorking { assistant.stop() } else { onReturn() } }
}

extension AssistPanel: NSPopoverDelegate {
    func popoverDidClose(_ notification: Notification) {
        closing = Self.press
        browsing = nil
        update()
    }
}

/// 비어 있을 때의 할 일 하나
@MainActor
final class IdeaRow: NSView {
    static let height: CGFloat = 36
    private let act: () -> Void
    private let idea: AssistIdea
    private var isHovering = false { didSet { if isHovering != oldValue { needsDisplay = true } } }
    /// 위아래 화살표로 옆의 줄로 간다.
    var onLeave: (Int) -> Void = { _ in }

    /// 오른쪽 끝의 옅은 말
    private let detail: String?

    init(_ idea: AssistIdea, detail: String? = nil, act: @escaping () -> Void) {
        (self.idea, self.detail, self.act) = (idea, detail, act)
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        heightAnchor.constraint(equalToConstant: Self.height).isActive = true
        focusRingType = .none
        toolTip = idea.ask
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        setAccessibilityLabel([idea.title, detail].compactMap { $0 }.joined(separator: ", "))
        setAccessibilityHelp(idea.ask)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { !isHiddenOrHasHiddenAncestor }
    override func becomeFirstResponder() -> Bool { needsDisplay = true; return true }
    override func resignFirstResponder() -> Bool { needsDisplay = true; return true }

    override func draw(_ dirtyRect: NSRect) {
        let isOn = isHovering || window?.firstResponder === self
        if isOn {
            Palette.plate.setFill()
            NSBezierPath(roundedRect: bounds, xRadius: Radius.row, yRadius: Radius.row).fill()
        }
        let color = isOn ? Palette.text : Palette.secondaryText
        do {
            let icon = Icon.symbol(idea.icon).image(points: 13)
            let size = icon.size
            icon.colored(color, in: self).draw(in: CGRect(x: 18 - size.width / 2, y: bounds.midY - size.height / 2, width: size.width, height: size.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
        let note = detail.map { NSAttributedString(string: $0, attributes: [.font: Typeface.label, .foregroundColor: Palette.secondaryText]) }
        let end = bounds.maxX - 10 - (note?.size().width.rounded(.up) ?? 0)
        note?.draw(at: NSPoint(x: end, y: bounds.midY - (note?.size().height ?? 0) / 2))
        let cut = NSMutableParagraphStyle()
        cut.lineBreakMode = .byTruncatingTail
        let text = NSAttributedString(string: idea.title, attributes: [.font: NSFont.systemFont(ofSize: 13, weight: .medium), .foregroundColor: Palette.text, .paragraphStyle: cut])
        let height = text.size().height
        text.draw(with: CGRect(x: 36, y: bounds.midY - height / 2, width: end - 36 - (note == nil ? 0 : 10), height: height), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
    }

    func rise(after delay: Double) {
        guard window?.isVisible == true, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        wantsLayer = true
        let (move, fade) = (CABasicAnimation(keyPath: "transform.translation.y"), CABasicAnimation(keyPath: "opacity"))
        (move.fromValue, move.toValue, fade.fromValue, fade.toValue) = (6, 0, 0, 1)
        for own in [move, fade] {
            (own.beginTime, own.duration, own.fillMode, own.timingFunction) = (CACurrentMediaTime() + delay, 0.18, .backwards, CAMediaTimingFunction(name: .easeOut))
            layer?.add(own, forKey: own.keyPath)
        }
    }

    override func mouseDown(with event: NSEvent) { act() }
    override func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: onLeave(-1)
        case .downArrow: onLeave(1)
        case .carriageReturn, .enter: act()
        case _ where event.charactersIgnoringModifiers == " ": act()
        default: super.keyDown(with: event)
        }
    }
    override func accessibilityPerformPress() -> Bool { act(); return true }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect], owner: self))
    }
    override func mouseEntered(with event: NSEvent) { isHovering = true }
    override func mouseExited(with event: NSEvent) { isHovering = false }
}
