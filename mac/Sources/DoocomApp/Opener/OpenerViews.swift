import AppKit
import DesignSystem
import DoocomKit

/// 여는 앱이 바뀌거나 앱이 앞으로 오면 다시 그리는 화면
@MainActor
class OpenerView: NSView {
    let openers: Openers

    init(_ openers: Openers) {
        self.openers = openers
        super.init(frame: .zero)
        NotificationCenter.default.addObserver(self, selector: #selector(renew), name: Openers.changed, object: openers)
        NotificationCenter.default.addObserver(self, selector: #selector(look), name: NSApplication.didBecomeActiveNotification, object: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func look() { openers.refresh() }
    @objc func renew() {}

    static let finder = "Finder에서 문서를 선택하고 파일 › 정보 가져오기 › 다음으로 열기에서 변경한 후 ‘모두 변경’을 클릭하세요."
    /// 바꾸지 못한 까닭과 사람이 할 일
    static func told(_ trouble: Openers.Trouble) -> String {
        switch trouble {
        case .place: "\(Brand.current.name)를 응용 프로그램 폴더로 이동하면 변경할 수 있습니다."
        case .some: "일부 형식을 변경할 수 없습니다. \(finder)"
        }
    }
}

/// 설정의 '한글 문서를 여는 앱': 지금 여는 앱과, 바꾸거나 되돌리는 단추
@MainActor
final class OpenerSetting: OpenerView {
    private let icon = NSImageView()
    private let name = Label("", Typeface.body)
    private let note = Label("", Typeface.label, Palette.secondaryText, wraps: true)
    private lazy var take = PushButton("두컴으로 열기") { [weak self] in self?.run { await $0.take() } }
    private lazy var back = PushButton("되돌리기") { [weak self] in self?.run { await $0.giveBack() } }

    override init(_ openers: Openers) {
        super.init(openers)
        icon.fixed(width: 24, height: 24)
        note.preferredMaxLayoutWidth = 510
        column([row([icon, name, take, back]), note]).pin(to: self)
        openers.refresh()
        renew()
    }

    private func run(_ act: @escaping @MainActor (Openers) async -> Void) { Task { [openers] in await act(openers) } }

    override func renew() {
        let app: Openers.App? = switch openers.now {
        case .ours: openers.own
        case .other(let own): own
        case .mixed, .none: nil
        }
        icon.image = app.map { NSWorkspace.shared.icon(forFile: $0.url.path) }
        icon.isHidden = app == nil
        name.stringValue = app?.name ?? (openers.now == .mixed ? "여는 앱이 여러 개입니다" : "여는 앱이 없습니다")
        let former = openers.former
        // 바꾸는 동안에도 흐리게 하지 않는다. 흐려지면 초점이 창으로 빠진다. 또 누르면 아무 일도 없다.
        let hadFocus = [take, back].contains { $0 === window?.firstResponder }
        // 되돌리는 단추의 이름이 어디로 돌아가는지 말한다.
        back.title = former.map { Wording.with("으로", "로", after: $0) + " 되돌리기" } ?? "되돌리기"
        (take.isHidden, back.isHidden) = (openers.now == .ours, former == nil)
        let told = openers.trouble.map(Self.told) ?? (openers.now == .ours && former == nil ? Self.finder : "")
        if note.stringValue != told { note.stringValue = told }
        note.isHidden = told.isEmpty
        // 누른 단추가 사라지면 초점이 창으로 빠진다.
        if hadFocus, !openers.isBusy, let next = [take, back].first(where: { !$0.isHidden }), window?.firstResponder !== next { window?.makeFirstResponder(next) }
        Announcer.say(openers.trouble.map(Self.told), from: self)
    }
}

/// 홈의 맨 위 한 줄. 한글 문서가 다른 앱으로 열리는 동안에만 있고, 닫았거나 한 번 바꿨으면 다시 보이지 않는다.
@MainActor
final class OpenerOffer: OpenerView {
    private let told = Label("", Typeface.label, Palette.secondaryText)
    private lazy var take = ToolButton("두컴으로 열기", icon: nil, look: .menu) { [weak self] _ in
        guard let self else { return }
        Task { [openers] in await openers.take() }
    }
    private lazy var close = ToolButton("이 안내 닫기", icon: .symbol("xmark")) { [weak self] _ in self?.finish(nil) }
    /// 다시 보이지 않게 적는다.
    private let onDone: () -> Void
    /// 줄이 사라진 뒤 초점이 갈 곳
    var next: () -> NSView? = { nil }
    var onGone: () -> Void = {}

    init(_ openers: Openers, onDone: @escaping () -> Void) {
        self.onDone = onDone
        super.init(openers)
        for own in [take, close] { own.takesFocus = true }
        told.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        told.lineBreakMode = .byTruncatingTail
        row([told, take, spacer(), close], spacing: Space.tiny).pin(to: self)
        renew()
    }

    private func finish(_ words: String?) {
        onDone()
        let hadFocus = [take, close].contains { $0 === window?.firstResponder }
        isHidden = true
        onGone()
        if hadFocus { window?.makeFirstResponder(next()) }
        Announcer.say(words, from: superview ?? self)
    }

    override func renew() {
        if openers.now == .ours, !isHidden { return finish("이제 한글 문서가 두컴으로 열립니다") }
        told.stringValue = switch (openers.trouble, openers.now) {
        case (.place?, _): Self.told(.place)
        case (.some?, _): "일부 형식을 변경할 수 없습니다. 설정 › 일반에서 확인할 수 있습니다."
        case (nil, .other(let own)): "한글 문서가 \(Wording.with("으로", "로", after: own.name)) 열립니다"
        case (nil, _): "한글 문서가 다른 앱으로 열립니다"
        }
        told.toolTip = told.stringValue
    }
}
