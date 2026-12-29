import AppKit
import DesignSystem
import DoocomKit

/// 업데이트 창. 확인부터 다시 켜기까지 한 자리에서 이어진다. 실패한 까닭도 사람이 닫을 때까지 여기에 있다.
@MainActor
final class UpdateView: Surface, OpeningScreen {
    private static let width: CGFloat = 460
    /// 바뀐 점이 이보다 길면 안에서 굴린다.
    private static let tallest: CGFloat = 210

    private let updates: Updates
    private let close: () -> Void
    private let title = Label("", Typeface.title, wraps: true)
    private let detail = Label("", Typeface.body, Palette.secondaryText, wraps: true)
    private let news = Prose.make()
    private let scroll = NSScrollView()
    private lazy var newsHeight = scroll.heightAnchor.constraint(equalToConstant: Self.tallest)
    private let box: NSStackView
    private let bar = NSProgressIndicator()
    private let buttons = row([], spacing: Space.small)
    /// 지금 보이는 것. 받는 비율은 뺀다: 바뀔 때마다 단추를 새로 만들면 누르던 것이 사라진다.
    private var shown: UpdatePhase?
    /// 글쇠를 받을 곳: 지금 할 일의 단추
    private(set) var start: NSView?

    /// 시험은 브라우저를 열지 않고 이것을 바꾼다.
    static var browse: (URL) -> Void = { _ = NSWorkspace.shared.open($0) }

    init(_ updates: Updates, close: @escaping () -> Void) {
        (self.updates, self.close) = (updates, close)
        box = column([Hairline(), scroll, Hairline()], spacing: 0)
        super.init(Palette.sheet)
        Backdrop(solid: Palette.panel).lay(under: self)
        let holder = Flipped()
        news.pin(to: holder, insets: NSEdgeInsets(top: Space.medium, left: 0, bottom: Space.medium, right: Space.medium))
        holder.translatesAutoresizingMaskIntoConstraints = false
        (scroll.documentView, scroll.drawsBackground, scroll.hasVerticalScroller, scroll.autohidesScrollers) = (holder, false, true, true)
        (bar.style, bar.controlSize, bar.maxValue) = (.bar, .small, 1)
        let head = row([LogoView(.leaf, size: 48), column([title, detail], spacing: Space.tiny)], spacing: Space.large)
        let stack = column([head, box, bar, buttons], spacing: Space.large)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        for own in [title, detail] { (own.preferredMaxLayoutWidth, own.lineBreakStrategy) = (Self.width - 48 - 48 - Space.large, .hangulWordPriority) }
        for own in [box, bar, buttons] as [NSView] { own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        for own in box.arrangedSubviews { own.widthAnchor.constraint(equalTo: box.widthAnchor).isActive = true }
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: Space.medium), stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 24), stack.widthAnchor.constraint(equalToConstant: Self.width - 48),
            newsHeight,
            holder.topAnchor.constraint(equalTo: scroll.contentView.topAnchor), holder.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor), holder.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
        ])
        news.setAccessibilityLabel("변경 사항")
        bar.setAccessibilityLabel("진행")
        NotificationCenter.default.addObserver(self, selector: #selector(update), name: Updates.changed, object: updates)
        update()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self, name: NSWindow.willCloseNotification, object: nil)
        if let window { NotificationCenter.default.addObserver(self, selector: #selector(closing), name: NSWindow.willCloseNotification, object: window) }
    }

    @objc private func closing() { updates.later() }
    override func cancelOperation(_ sender: Any?) { close() }

    @objc private func update() {
        let phase = updates.phase
        if case .downloading(_, let fraction) = phase { show(fraction) }
        let own = if case .downloading(let release, _) = phase { UpdatePhase.downloading(release, nil) } else { phase }
        guard own != shown else { return }
        shown = own
        (title.stringValue, detail.stringValue) = Self.words(phase, now: updates.version)
        let text = phase.release?.news ?? ""
        if news.source != text { news.show(text) }
        box.isHidden = text.isEmpty
        bar.isHidden = ![.checking, .downloading, .unpacking, .quitting].contains(phase.stage)
        if case .downloading = phase {} else { show(nil) }
        makeButtons(phase)
        fit()
        Announcer.say("\(title.stringValue). \(detail.stringValue)", from: self)
    }

    /// 비율을 모르면 끝이 없는 막대다.
    private func show(_ fraction: Double?) {
        // 움직이는 채로 비율을 주면 끝이 없는 막대로 계속 그려진다.
        if fraction != nil || bar.isHidden { bar.stopAnimation(nil) }
        bar.isIndeterminate = fraction == nil
        if let fraction { bar.doubleValue = fraction } else if !bar.isHidden { bar.startAnimation(nil) }
        bar.setAccessibilityValueDescription(fraction.map { "\(Int(($0 * 100).rounded()))%" })
    }

    /// 지금의 일과, 그다음에 어떻게 되는지
    static func words(_ phase: UpdatePhase, now: String) -> (title: String, detail: String) {
        switch phase {
        case .none: ("업데이트", "지금 버전은 \(now)입니다.")
        case .checking: ("업데이트를 확인하는 중", "지금 버전은 \(now)입니다.")
        case .latest: ("최신 버전입니다", "지금 버전은 \(now)입니다.")
        case .found(let own): (Wording.with("으로", "로", after: own.version) + " 업데이트할 수 있습니다", "지금 버전은 \(now)입니다.")
        case .downloading(let own, _): ("\(own.version) 다운로드 중", "윈도우를 닫아도 다운로드가 계속됩니다. 다운로드하는 동안 문서를 편집할 수 있습니다.")
        case .unpacking(let own): ("\(own.version) 다운로드 중", "다운로드한 파일을 확인하고 있습니다.")
        case .ready(let own, false): (Wording.with("을", "를", after: own.version) + " 설치할 준비가 되었습니다", "앱을 종료하면 업데이트한 후 재실행합니다.")
        case .ready(let own, true): (Wording.with("을", "를", after: own.version) + " 설치할 준비가 되었습니다", "재실행하면 열려 있던 문서를 다시 엽니다. 지금 재실행하지 않아도 앱을 종료할 때 업데이트됩니다.")
        case .quitting: ("재실행하는 중", "앱을 업데이트하고 열려 있던 문서를 다시 엽니다.")
        case .failed(let own): ("업데이트할 수 없습니다", own.text)
        }
    }

    private func makeButtons(_ phase: UpdatePhase) {
        let later = { [weak self] in PushButton("나중에") { self?.close() } }
        let views: [PushButton] = switch phase {
        case .none, .latest: [PushButton("닫기", isPrimary: true, key: "\r") { [weak self] in self?.close() }]
        case .checking, .downloading: [PushButton("취소") { [weak self] in
            self?.updates.stop()
            self?.close()
        }]
        case .found: [later(), PushButton("업데이트", isPrimary: true, key: "\r") { [weak self] in self?.updates.install() }]
        case .unpacking, .quitting: []
        case .ready(_, let canCancel): (canCancel ? [PushButton("업데이트 취소") { [weak self] in
            self?.updates.cancel()
            self?.close()
        }] : []) + [later(), PushButton("지금 재실행", isPrimary: true, key: "\r") { [weak self] in self?.updates.relaunch() }]
        case .failed(let own): [PushButton("닫기") { [weak self] in self?.close() }] + own.ways.reversed().map { way in
            switch way {
            case .again: PushButton("다시 시도", isPrimary: true, key: "\r") { [weak self] in self?.updates.check() }
            case .download: PushButton("직접 다운로드") { URL(string: Brand.current.repository + "/releases/latest").map(Self.browse) }
            }
        }
        }
        let held = window?.firstResponder is PushButton || window?.firstResponder === window
        buttons.arrangedSubviews.forEach { $0.removeFromSuperview() }
        // 거두는 것은 이어 가는 단추와 떨어뜨려 둔다.
        let isCancelFirst = views.first?.title == "업데이트 취소"
        for (index, own) in views.enumerated() {
            if index == (isCancelFirst ? 1 : 0) { buttons.addArrangedSubview(spacer()) }
            buttons.addArrangedSubview(own)
        }
        buttons.isHidden = views.isEmpty
        start = views.last
        FocusOrder.link(self)
        // 누른 단추가 사라졌다. 초점이 창으로 빠지면 글쇠로 이어 갈 곳이 없다.
        if held, let start { window?.makeFirstResponder(start) }
    }

    /// 내용의 높이에 창을 맞춘다. 위쪽 끝은 제자리다.
    private func fit() {
        layoutSubtreeIfNeeded()
        newsHeight.constant = min(Self.tallest, news.intrinsicContentSize.height + 2 * Space.medium)
        let bar = window.map { $0.frame.height - $0.contentLayoutRect.height } ?? 0
        let height = [Space.medium, subviews.compactMap { $0 as? NSStackView }.first?.fittingSize.height ?? 0, Space.huge].reduce(0, +) + bar
        setFrameSize(NSSize(width: Self.width, height: height))
        guard let window, window.contentView === self else { return }
        let top = window.frame.maxY
        window.setContentSize(frame.size)
        window.setFrameTopLeftPoint(NSPoint(x: window.frame.minX, y: top))
    }
}
