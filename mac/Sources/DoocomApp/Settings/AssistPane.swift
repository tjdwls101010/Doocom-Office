import AppKit
import DesignSystem
import DoocomKit

/// 설정의 '두컴 AI': 켜고 끄기, 어느 AI에게 부탁할지, 보낸 글이 어디로 가는지. 끝의 '터미널'은 두컴 AI를 켜지 않아도 쓴다.
@MainActor
final class AssistPane: NSView {
    private let preferences: Preferences
    private let center: AssistCenter
    private let rows = column([], spacing: 0)
    private lazy var toggle = CheckBox("두컴 AI 사용") { [weak self] in self?.turn($0) }
    private lazy var mode = ChoiceField("새로 연 문서의 모드", Assistant.Mode.allCases.filter { $0 != .auto }.map { .init($0.rawValue, "\($0.name): \($0.told)") }) { [weak self] in Assistant.Mode(rawValue: $0).map { self?.preferences.assistMode = $0 } }
    private lazy var keeps = CheckBox("지난 대화를 이 Mac에 보관") { [weak self] in self?.preferences.assistKeeps = $0 }
    private lazy var opens = CheckBox("터미널에서 열린 문서 사용") { [weak self] in self?.preferences.assistOpens = $0 }
    private lazy var clear = PushButton("모두 삭제…") { [weak self] in self?.clearRecords() }
    private lazy var again = PushButton("다시 확인") { [weak self] in self?.look() }
    private let body = column([], spacing: Space.medium)
    /// 터미널에서 열린 문서에 닿는 길은 두컴 AI의 것이라 꺼 두면 없다.
    private let door = column([], spacing: Space.medium)
    private let terminal: NSStackView

    init(preferences: Preferences, center: AssistCenter = .shared, skill: SkillSetting? = nil) {
        (self.preferences, self.center) = (preferences, center)
        terminal = column([Label("터미널", Typeface.strong), skill ?? SkillSetting(), door], spacing: Space.medium)
        super.init(frame: .zero)
        let intro = Label("열린 문서를 읽고 편집하는 AI를 문서 옆에 표시합니다. 요청할 때만 문서의 글을 전송합니다.", Typeface.body, Palette.secondaryText, wraps: true)
        // 묶음의 끝에 있는 안내문. 뒤를 넓게 띄운다.
        let (aboutMode, aboutRecords) = (Label("‘자동’은 윈도우마다 따로 선택합니다.", Typeface.label, Palette.secondaryText), Label("외부로 전송하지 않습니다. 암호가 걸린 문서의 대화는 보관하지 않습니다.", Typeface.label, Palette.secondaryText, wraps: true))
        for own in [
            Label("AI", Typeface.strong), Label("이 Mac에 설치된 AI와 해당 AI의 로그인을 사용합니다. 앱은 암호나 로그인 정보를 읽지 않습니다.", Typeface.label, Palette.secondaryText, wraps: true), rows, row([again, spacer()]),
            Label("모드", Typeface.strong), mode, aboutMode,
            Label("지난 대화", Typeface.strong), row([keeps, spacer(), clear]), aboutRecords,
        ] as [NSView] {
            body.addArrangedSubview(own)
            if own is Label || own === rows || own === keeps.superview { own.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true }
        }
        for own in [opens, Label("터미널의 AI나 스크립트가 doocom 명령에 --open을 붙여 열린 문서를 읽고 고칩니다. 켜면 이 Mac의 다른 프로그램도 열린 문서를 읽고 고칠 수 있습니다. 고친 곳은 표시되고, 저장은 하지 않습니다.", Typeface.label, Palette.secondaryText, wraps: true)] as [NSView] {
            door.addArrangedSubview(own)
            if own is Label { own.widthAnchor.constraint(equalTo: door.widthAnchor).isActive = true }
        }
        for own in terminal.arrangedSubviews.dropFirst() { own.widthAnchor.constraint(equalTo: terminal.widthAnchor).isActive = true }
        let stack = column([toggle, intro, body, terminal], spacing: Space.medium)
        for own in [intro, body] { stack.setCustomSpacing(Space.huge, after: own) }
        for own in [again.superview, aboutMode] { own.map { body.setCustomSpacing(Space.huge, after: $0) } }
        // 셋의 줄과 설정이 창보다 길다. 창을 키우지 않고 굴린다.
        let (scroll, holder) = (NSScrollView(), Flipped())
        stack.pin(to: holder, insets: NSEdgeInsets(top: 0, left: 24, bottom: 20, right: 24))
        (scroll.documentView, scroll.drawsBackground, scroll.hasVerticalScroller, scroll.autohidesScrollers) = (holder, false, true, true)
        holder.translatesAutoresizingMaskIntoConstraints = false
        scroll.pin(to: self)
        NSLayoutConstraint.activate([holder.topAnchor.constraint(equalTo: scroll.contentView.topAnchor), holder.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor), holder.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor)])
        for own in [intro, body, terminal] as [NSView] { own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        for own in [intro] + (body.arrangedSubviews + door.arrangedSubviews).compactMap({ $0 as? Label }) { own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal) }
        for name in [AssistCenter.changed, Preferences.changed, AssistRecords.changed] { NotificationCenter.default.addObserver(self, selector: #selector(update), name: name, object: nil) }
        update()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        // 켜기 전에는 이 Mac을 뒤지지 않는다.
        guard window != nil, preferences.assistIsOn else { return }
        if center.found == nil { look() } else { center.refreshModels(for: preferences) }
    }

    private func turn(_ isOn: Bool) {
        preferences.assistIsOn = isOn
        if isOn { look() } else { center.close() }
        update()
    }

    private func look() { center.look(for: preferences) }

    @objc private func update() {
        toggle.show(preferences.assistIsOn)
        (body.isHidden, door.isHidden) = (!preferences.assistIsOn, !preferences.assistIsOn)
        guard preferences.assistIsOn else { return }
        mode.show(preferences.assistMode.rawValue)
        again.isEnabled = !center.isLooking
        keeps.show(preferences.assistKeeps)
        opens.show(preferences.assistOpens)
        clear.isEnabled = !center.records.isEmpty
        rows.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for (index, kind) in AssistCenter.order.enumerated() {
            if index > 0 {
                let line = Hairline()
                rows.addArrangedSubview(line)
                line.widthAnchor.constraint(equalTo: rows.widthAnchor).isActive = true
            }
            let own = connection(kind)
            rows.addArrangedSubview(own)
            own.widthAnchor.constraint(equalTo: rows.widthAnchor).isActive = true
        }
    }

    /// 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var askClear: () -> Bool = {
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = ("보관한 대화를 모두 삭제하겠습니까?", "모든 문서의 지난 대화가 삭제됩니다. 이 동작은 취소할 수 없습니다. 문서는 변경되지 않습니다.")
        alert.addButton(withTitle: "모두 삭제").hasDestructiveAction = true
        alert.addButton(withTitle: "취소").keyEquivalent = "\u{1b}"
        return alert.runModal() == .alertFirstButtonReturn
    }

    private func clearRecords() {
        guard Self.askClear(), !center.records.removeAll() else { return }
        Self.tellLeft()
    }

    /// 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var tellLeft: () -> Void = {
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = ("지난 대화를 모두 삭제할 수 없습니다", "일부가 이 Mac에 남아 있습니다. 잠시 후 다시 시도하세요.")
        alert.runModal()
    }

    /// AI 하나의 줄. 셋이 똑같은 꼴이다.
    private func connection(_ kind: String) -> NSView {
        let company = AssistCenter.companies[kind]
        let agent = center.agent(kind)
        let isUsual = preferences.assistAgent == kind || preferences.assistAgent == nil && center.ready.first?.kind == kind
        let status = center.isLooking && agent == nil ? "확인하는 중" : AgentStatus.told(agent)
        let dot = StatusDot(agent?.program == nil ? .missing : agent?.status == .signedIn ? .good : .bad)
        var tools: [NSView] = []
        switch agent {
        case let own? where own.program != nil && own.status != .signedOut:
            tools = isUsual ? [Label("기본", Typeface.body, Palette.secondaryText)] : [PushButton("기본으로 사용") { [weak self] in self?.preferences.assistAgent = kind }]
        case let own? where own.status == .signedOut && own.program != nil: tools = [PushButton("로그인…") { [weak self] in self.map { $0.center.logIn(own.login, for: $0.preferences) } }]
        default: tools = [PushButton("설치 방법") { company?.install.map { _ = NSWorkspace.shared.open($0) } }]
        }
        let head = row([AgentMarkView(kind, side: 18), Label(company?.name ?? kind, NSFont.systemFont(ofSize: 13, weight: .medium)), dot, Label([company?.program, status].compactMap { $0 }.joined(separator: " · "), Typeface.body, Palette.secondaryText), spacer()] + tools)
        let place = agent?.program.map { ($0 as NSString).abbreviatingWithTildeInPath }
        let program = Label(place ?? "찾을 수 없습니다", Typeface.label, Palette.secondaryText)
        (program.lineBreakMode, program.toolTip) = (.byTruncatingMiddle, agent?.program)
        program.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let choose = ToolButton("직접 선택…", icon: nil, look: .menu) { [weak self] _ in self?.choose(kind) }
        choose.takesFocus = true
        let terms = ToolButton("약관", icon: nil, look: .menu) { _ in company?.terms.map { _ = NSWorkspace.shared.open($0) } }
        terms.takesFocus = true
        terms.setAccessibilityLabel("\(company?.name ?? kind) 약관 보기")
        let note = Label(company?.note ?? "", Typeface.label, Palette.secondaryText, wraps: true)
        note.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let stack = column([head, row([program, choose, spacer()], spacing: Space.tiny), row([note, terms])], spacing: 3)
        if isUsual, let agent, agent.program != nil { stack.insertArrangedSubview(choices(agent), at: 1) }
        stack.edgeInsets = NSEdgeInsets(top: 10, left: 0, bottom: 10, right: 0)
        for own in stack.arrangedSubviews { own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        return stack
    }

    /// 기본으로 쓰는 AI의 모델과 추론 강도. 부탁하는 칸에서 고르는 것과 같은 값이다.
    private func choices(_ agent: AssistAgent) -> NSView {
        let known = center.choices(agent, preferences)
        let options = [.init("", known.usual)] + known.models.map { ChoiceField.Option($0.id, ModelChoices.title($0)) } + known.older.map { .init($0.id, ModelChoices.title($0), group: ModelChoices.oldGroup) }
        let model = ChoiceField("모델", options) { [weak self] in self?.preferences.assistModels[agent.kind] = $0.isEmpty ? nil : $0 }
        model.show(known.chosen ?? "")
        var own: [NSView] = [model]
        if !known.efforts.isEmpty {
            let effort = ChoiceField("추론 강도", known.efforts.map { .init($0, ModelChoices.name(ofEffort: $0)) }) { [weak self] in self?.preferences.assistEfforts[agent.kind] = $0 }
            effort.show(known.effort)
            own += [Label("추론 강도", Typeface.body, Palette.secondaryText), effort]
        }
        let fields = row([Label("모델", Typeface.body, Palette.secondaryText)] + own + [spacer()])
        guard let trouble = known.trouble else { return fields }
        return column([fields, Label(trouble, Typeface.label, Palette.secondaryText)], spacing: 3)
    }

    private func choose(_ kind: String) {
        guard let window else { return }
        let panel = NSOpenPanel()
        (panel.prompt, panel.message, panel.showsHiddenFiles) = ("선택", "\(AssistCenter.name(kind))의 실행 파일(\(kind))을 선택하세요.", true)
        panel.beginSheetModal(for: window) { [weak self] in
            guard $0 == .OK, let url = panel.url else { return }
            self?.preferences.assistPrograms[kind] = url.path
            self?.look()
        }
    }
}

/// 됨, 안 됨, 없음. 색만으로 말하지 않게 꼴도 다르다.
@MainActor
private final class StatusDot: NSView {
    enum Kind { case good, bad, missing }
    private let kind: Kind

    init(_ kind: Kind) {
        self.kind = kind
        super.init(frame: .zero)
        fixed(width: 8, height: 8)
        setAccessibilityElement(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func draw(_ dirtyRect: NSRect) {
        let ring = NSBezierPath(ovalIn: bounds.insetBy(dx: 0.75, dy: 0.75))
        switch kind {
        case .good: Palette.text.setFill(); NSBezierPath(ovalIn: bounds).fill()
        case .bad: Palette.danger.setFill(); NSBezierPath(rect: bounds.insetBy(dx: 1, dy: 1)).fill()
        case .missing: Palette.secondaryText.setStroke(); ring.lineWidth = 1.5; ring.stroke()
        }
    }
}
