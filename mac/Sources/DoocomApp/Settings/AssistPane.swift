import AppKit
import DesignSystem
import DoocomKit

/// 설정의 '두컴 AI': 켜고 끄기, 어느 AI에게 부탁할지, 보낸 글이 어디로 가는지
@MainActor
final class AssistPane: NSView {
    private let preferences: Preferences
    private let center: AssistCenter
    private let rows = column([], spacing: 0)
    private lazy var toggle = CheckBox("두컴 AI 쓰기") { [weak self] in self?.turn($0) }
    private lazy var mode = ChoiceField("새로 연 문서의 모드", Assistant.Mode.allCases.filter { $0 != .auto }.map { .init($0.rawValue, "\($0.name): \($0.told)") }) { [weak self] in Assistant.Mode(rawValue: $0).map { self?.preferences.assistMode = $0 } }
    private lazy var again = PushButton("다시 확인") { [weak self] in self?.look() }
    private let body = column([], spacing: Space.medium)

    init(preferences: Preferences, center: AssistCenter = .shared) {
        (self.preferences, self.center) = (preferences, center)
        super.init(frame: .zero)
        let intro = Label("열어 둔 문서를 보고 고치는 AI를 문서 옆에 둡니다. 부탁할 때만 문서의 글을 보냅니다.", Typeface.body, Palette.secondaryText, wraps: true)
        for own in [
            Label("AI", Typeface.strong), Label("이 Mac에 깔아 둔 AI를 그대로 씁니다. 로그인도 그 AI의 것이고, 앱은 비밀번호나 열쇠를 읽지 않습니다.", Typeface.label, Palette.secondaryText, wraps: true), rows, row([again, spacer()]),
            Label("모드", Typeface.strong), mode, Label("‘자동’은 창마다 그때그때 고릅니다.", Typeface.label, Palette.secondaryText),
        ] as [NSView] {
            body.addArrangedSubview(own)
            if own is Label || own === rows { own.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true }
        }
        let stack = column([toggle, intro, body], spacing: Space.medium)
        stack.setCustomSpacing(Space.huge, after: intro)
        stack.pin(to: self)
        for own in [intro, body] as [NSView] { own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        for own in [intro] + body.arrangedSubviews.compactMap({ $0 as? Label }) { own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal) }
        for name in [AssistCenter.changed, Preferences.changed] { NotificationCenter.default.addObserver(self, selector: #selector(update), name: name, object: nil) }
        update()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        // 켜기 전에는 이 Mac을 뒤지지 않는다.
        if window != nil, preferences.assistIsOn, center.found == nil { look() }
    }

    private func turn(_ isOn: Bool) {
        preferences.assistIsOn = isOn
        if isOn { look() } else { center.close() }
        update()
    }

    private func look() { center.look(programs: preferences.assistPrograms) }

    @objc private func update() {
        toggle.show(preferences.assistIsOn)
        body.isHidden = !preferences.assistIsOn
        guard preferences.assistIsOn else { return }
        mode.show(preferences.assistMode.rawValue)
        again.isEnabled = !center.isLooking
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
            tools = isUsual ? [Label("기본으로 씀", Typeface.body, Palette.secondaryText)] : [PushButton("기본으로 쓰기") { [weak self] in self?.preferences.assistAgent = kind }]
        case let own? where own.status == .signedOut && own.program != nil: tools = [PushButton("로그인…") { Terminal.run(own.login) }]
        default: tools = [PushButton("까는 법") { company?.install.map { _ = NSWorkspace.shared.open($0) } }]
        }
        let head = row([dot, Label(company?.name ?? kind, NSFont.systemFont(ofSize: 13, weight: .medium)), Label(status, Typeface.body, Palette.secondaryText), spacer()] + tools)
        let place = agent?.program.map { ($0 as NSString).abbreviatingWithTildeInPath }
        let program = Label(place ?? "찾지 못했습니다", Typeface.label, Palette.secondaryText)
        (program.lineBreakMode, program.toolTip) = (.byTruncatingMiddle, agent?.program)
        program.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let choose = ToolButton("직접 고르기…", icon: nil, look: .menu) { [weak self] _ in self?.choose(kind) }
        choose.takesFocus = true
        let terms = ToolButton("약관", icon: nil, look: .menu) { _ in company?.terms.map { _ = NSWorkspace.shared.open($0) } }
        terms.takesFocus = true
        terms.setAccessibilityLabel("\(company?.name ?? kind) 약관 보기")
        let note = Label(company?.note ?? "", Typeface.label, Palette.secondaryText, wraps: true)
        note.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let stack = column([head, row([program, choose, spacer()], spacing: Space.tiny), row([note, terms], align: .firstBaseline)], spacing: 3)
        stack.edgeInsets = NSEdgeInsets(top: 10, left: 0, bottom: 10, right: 0)
        for own in stack.arrangedSubviews { own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        return stack
    }

    private func choose(_ kind: String) {
        guard let window else { return }
        let panel = NSOpenPanel()
        (panel.prompt, panel.message, panel.showsHiddenFiles) = ("고르기", "\(AssistCenter.name(kind))의 실행 파일(\(kind))을 고르세요.", true)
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
