import AppKit
import DesignSystem
import DoocomKit

/// 처음 켰거나 쓸 수 있는 AI가 없을 때 대화 자리에 놓이는 카드. 어느 AI에게 부탁할지 고르고, 글이 어디로 가는지 한 번 말한다.
@MainActor
final class SetupCard: Plate {
    private let stack = NSStackView()
    private var shown: (found: AssistAgents?, isLooking: Bool)?
    private(set) var first: NSView?

    var onChoose: (String) -> Void = { _ in }
    var onLogin: (AssistAgent) -> Void = { _ in }
    var onRefresh: () -> Void = {}
    var onSettings: () -> Void = {}

    init() {
        super.init()
        (stack.orientation, stack.spacing, stack.alignment) = (.vertical, Space.medium, .leading)
        stack.pin(to: self, insets: NSEdgeInsets(top: 16, left: 16, bottom: 16, right: 16))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func update(_ found: AssistAgents?, isLooking: Bool) {
        guard shown?.found != found || shown?.isLooking != isLooking || shown == nil else { return }
        shown = (found, isLooking)
        stack.arrangedSubviews.forEach { $0.removeFromSuperview() }
        first = nil
        let ready = AssistCenter.order.compactMap { kind in found?.agents.first { $0.kind == kind } }
        let canUse = ready.contains { $0.program != nil && $0.status != .signedOut }
        add(Label("사용할 AI를 선택하세요", Typeface.heading, Palette.text, wraps: true))
        add(Label("이 Mac에 설치된 AI를 사용합니다. 요청할 때만 문서의 글이 해당 회사로 전송됩니다.", Typeface.body, Palette.secondaryText, wraps: true))
        guard found != nil || !isLooking else {
            let line = WorkingLine()
            line.text = "이 Mac의 AI를 찾는 중"
            add(line)
            return
        }
        for kind in AssistCenter.order { add(self.row(kind, ready.first { $0.kind == kind })) }
        if !canUse { add(Label("설치하거나 로그인한 뒤 ‘다시 확인’을 누르세요.", Typeface.body, Palette.secondaryText, wraps: true)) }
        let again = PillButton(isLooking ? "확인하는 중" : "다시 확인", height: 26) { [weak self] in self?.onRefresh() }
        again.isEnabled = !isLooking
        stack.addArrangedSubview(again)
        if first == nil { first = again }
    }

    private func add(_ view: NSView) {
        (view as? Label).map { $0.tell($0.stringValue) }
        stack.addArrangedSubview(view)
        view.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
    }

    private func row(_ kind: String, _ agent: AssistAgent?) -> NSView {
        let company = AssistCenter.companies[kind]
        let status = AgentStatus.told(agent)
        let words = column([Label("\(company?.name ?? kind)", NSFont.systemFont(ofSize: 13, weight: .medium)), Label("\(company?.program ?? "") · \(status)", Typeface.label, Palette.secondaryText)], spacing: 1)
        let button: PillButton
        switch agent {
        case let own? where own.program == nil: button = PillButton("설치 방법", height: 26) { company?.install.map { _ = NSWorkspace.shared.open($0) } }
        case let own? where own.status == .signedOut: button = PillButton("로그인…", height: 26) { [weak self] in self?.onLogin(own) }
        case .some:
            button = PillButton("사용", isPrimary: true, height: 26) { [weak self] in self?.onChoose(kind) }
            if first == nil { first = button }
        case nil: button = PillButton("설치 방법", height: 26) { company?.install.map { _ = NSWorkspace.shared.open($0) } }
        }
        button.setAccessibilityLabel("\(company?.name ?? kind) \(button.title)")
        button.toolTip = company?.note
        return DesignSystem.row([AgentMarkView(kind, side: 24), words, spacer(), button], spacing: 10)
    }
}

/// 암호 문서의 글을 보내기 전에 한 번 묻는다. 문서마다, AI마다 한 번이다.
@MainActor
final class LockCard: Plate {
    private let told = Label("", Typeface.reading, Palette.text, wraps: true)
    private lazy var send = PillButton("보내기", isPrimary: true) { [weak self] in self?.onAnswer(true) }
    private lazy var keep = PillButton("보내지 않음") { [weak self] in self?.onAnswer(false) }
    var onAnswer: (Bool) -> Void = { _ in }
    /// 잘못 누른 Return이 보내지 않게, 처음 초점은 보내지 않는 쪽이다.
    var first: NSView { keep }

    init() {
        super.init()
        told.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let stack = column([told, row([send, keep], spacing: Space.small)], spacing: Space.medium)
        stack.pin(to: self, insets: NSEdgeInsets(top: 14, left: 14, bottom: 14, right: 14))
        told.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        isHidden = true
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("암호 문서")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// `kind`가 없으면 터미널의 프로그램이 읽으려는 것이다.
    func update(_ kind: String?) {
        guard let kind else {
            let text = "암호가 걸린 문서입니다. 터미널의 프로그램이 이 문서를 읽고 고치려 합니다. 허용하면 문서를 닫을 때까지 묻지 않습니다."
            return show(text, "허용", "허용 안 함")
        }
        show("암호가 걸린 문서입니다. 요청하면 문서의 글이 암호 없이 \(AssistCenter.companies[kind]?.owner ?? AssistCenter.name(kind))에 보내집니다. 이 문서에서는 한 번만 묻습니다.", "보내기", "보내지 않음")
    }

    private func show(_ text: String, _ yes: String, _ no: String) {
        if told.stringValue != text { told.tell(text) }
        (send.title, keep.title) = (yes, no)
        for own in [send, keep] { own.setAccessibilityLabel(own.title) }
    }
}

/// AI 하나의 형편을 말로
@MainActor
enum AgentStatus {
    static func told(_ agent: AssistAgent?) -> String {
        guard let agent, agent.program != nil else { return "설치되지 않음" }
        return switch agent.status {
        case .signedIn: agent.plan.map { "로그인됨(\($0))" } ?? "로그인됨"
        case .signedOut: "로그인되지 않음"
        case .unknown: "로그인을 확인할 수 없음"
        }
    }
}

/// 로그인은 그 회사의 명령과 화면이 한다. 앱은 터미널을 열어 줄 뿐이다.
@MainActor
enum Terminal {
    /// 시험은 이것을 바꾼다.
    static var run: (String) -> Void = { command in
        // 자동화 권한을 묻지 않고 터미널에서 실행하는 길이다. 앱의 PATH가 아니라 로그인 셸의 것을 쓴다.
        let file = FileManager.default.temporaryDirectory.appending(path: "두컴 AI 로그인.command")
        let script = "#!/bin/zsh -il\nclear\n\(command)\necho\necho '끝났으면 이 창을 닫고 두컴오피스로 돌아가세요.'\n"
        do {
            try script.write(to: file, atomically: true, encoding: .utf8)
            try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: file.path)
            NSWorkspace.shared.open(file)
        } catch { NSSound.beep() }
    }
}
