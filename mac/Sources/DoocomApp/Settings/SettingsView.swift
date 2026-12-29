import AppKit
import DesignSystem
import DoocomKit

/// 설정: 모습, 맞춤법과 새 문서, 두컴 AI, 단축키
@MainActor
final class SettingsView: Surface {
    private let preferences: Preferences
    private let list: CommandList
    private let recorder = ShortcutRecorder()
    private let note = Label("", Typeface.label, Palette.secondaryText, wraps: true)
    private let looks: LooksPane
    private let general: NSView
    private let shortcuts = NSView()
    private let assist: AssistPane
    private lazy var resetAll = PushButton("모두 기본값으로 복원") { [weak self] in self?.resetShortcuts() }
    private lazy var strip = TabStrip(["외관", "일반", "두컴 AI", "단축키"], name: "설정") { [weak self] in self?.show($0) }

    init(preferences: Preferences) {
        self.preferences = preferences
        list = CommandList(keymap: preferences.keymap)
        (looks, general, assist) = (LooksPane(preferences: preferences), Self.makeGeneral(preferences), AssistPane(preferences: preferences))
        super.init(Palette.sheet)
        Backdrop(solid: Palette.panel).lay(under: self)
        setFrameSize(NSSize(width: 560, height: 690))
        strip.translatesAutoresizingMaskIntoConstraints = false
        addSubview(strip)
        NSLayoutConstraint.activate([strip.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: 16), strip.centerXAnchor.constraint(equalTo: centerXAnchor), strip.heightAnchor.constraint(equalToConstant: Height.control)])
        makeShortcuts()
        for view in [looks, general, assist, shortcuts] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
            // 굴리는 장은 막대가 창의 끝에 붙도록 여백을 제 안에 둔다.
            let side: CGFloat = view === assist ? 0 : 24
            NSLayoutConstraint.activate([
                view.topAnchor.constraint(equalTo: strip.bottomAnchor, constant: 20), view.leadingAnchor.constraint(equalTo: leadingAnchor, constant: side),
                view.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -side), view.bottomAnchor.constraint(lessThanOrEqualTo: bottomAnchor, constant: -20),
            ])
        }
        shortcuts.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -20).isActive = true
        assist.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -20).isActive = true
        show(0)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    static let assistTab = 2
    func select(_ index: Int) { strip.select(index) }
    private func show(_ index: Int) { (looks.isHidden, general.isHidden, assist.isHidden, shortcuts.isHidden) = (index != 0, index != 1, index != Self.assistTab, index != 3) }

    // MARK: 일반

    private static func makeGeneral(_ preferences: Preferences) -> NSView {
        let format = ChoiceField("새 문서의 형식", HancomDocument.formats.map { .init($0.key, $0.key == "hwpx" ? "\($0.name), 권장" : $0.name) }) { preferences.newDocumentFormat = $0 }
        format.show(preferences.newDocumentFormat)
        let spelling = CheckBox(CommandTable["tools.spelling"].name) { preferences.spelling = $0 }
        spelling.show(preferences.spelling)
        let opens = ChoiceField("문서를 열 때", [.init("tab", "새 탭으로"), .init("window", "새 윈도우로")]) { preferences.opensTabs = $0 == "tab" }
        opens.show(preferences.opensTabs ? "tab" : "window")
        let places = row([Label("문서를 열 때", Typeface.body, Palette.secondaryText), opens])
        let updates = CheckBox("하루에 한 번 새 버전 확인") { preferences.updatesDaily = $0 }
        updates.show(preferences.updatesDaily)
        let told = Label("GitHub에 새 버전이 있는지만 묻습니다. 문서나 사용 기록은 보내지 않습니다.", Typeface.label, Palette.secondaryText)
        let note = Label("기존 문서는 원래 형식으로 저장합니다. 이 설정은 새 문서에만 적용됩니다.", Typeface.label, Palette.secondaryText)
        let icons = PickGrid("앱 아이콘", columns: 2, cell: CGSize(width: 116, height: 116), gap: Space.large, Logo.allCases.map { logo in
            .init(value: logo.rawValue, name: logo.name) { rect, color in
                logo.draw(in: CGRect(x: rect.midX - 38, y: rect.minY + 8, width: 76, height: 76), preferences.shownTint)
                let name = NSAttributedString(string: logo.name, attributes: [.font: Typeface.body, .foregroundColor: color])
                name.draw(at: NSPoint(x: rect.midX - name.size().width / 2, y: rect.maxY - 26))
            }
        }) { Logo(rawValue: $0).map { preferences.icon = $0 } }
        icons.show(preferences.icon.rawValue)
        let tint = ChoiceField("앱 아이콘의 색", [.init("", "시스템에 맞춤")] + Logo.Tint.allCases.map { .init($0.rawValue, $0.name) }) { [weak icons] in
            preferences.iconTint = Logo.Tint(rawValue: $0)
            icons?.needsDisplay = true
        }
        tint.show(preferences.iconTint?.rawValue ?? "")
        let icon = Label("앱이 실행되는 동안 Dock의 아이콘에 적용됩니다. 종료하면 macOS의 아이콘 스타일을 따릅니다.", Typeface.label, Palette.secondaryText)
        let opener = OpenerSetting(.shared)
        let stack = column([Label("한글 문서를 여는 앱", Typeface.strong), opener, Label("문서", Typeface.strong), places, row([Label("새 문서의 형식", Typeface.body, Palette.secondaryText), format]), note, Label("맞춤법", Typeface.strong), spelling,
            Label("앱 아이콘", Typeface.strong), icons, row([Label("색", Typeface.body, Palette.secondaryText), tint]),
            icon, Label("업데이트", Typeface.strong), updates, told,
        ])
        for own in [opener, spelling, note, icon] { stack.setCustomSpacing(Space.huge, after: own) }
        return stack
    }

    // MARK: 단축키

    private func makeShortcuts() {
        let box = TextBox("기능 검색", placeholder: "변경할 기능 검색", icon: .symbol("magnifyingglass")) { [weak self] in self?.list.search($0) }
        let set = PushButton("이 키로 변경") { [weak self] in self?.assign() }
        let off = PushButton("끄기") { [weak self] in self?.change { $0[$1] = [] } }
        let reset = PushButton("기본값으로 복원") { [weak self] in self?.change { $0[$1] = nil } }
        note.preferredMaxLayoutWidth = 510
        list.onSelect = { [weak self] _ in self?.recorder.clear(); self?.explain() }
        recorder.onChange = { [weak self] in self?.explain() }
        let stack = column([box, list, Hairline(), row([recorder, set, off, reset, spacer()]), note, row([spacer(), resetAll])], spacing: Space.medium)
        stack.pin(to: shortcuts)
        for view in stack.arrangedSubviews { view.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        list.setContentHuggingPriority(.init(1), for: .vertical)
        explain()
    }

    private func change(_ edit: (inout [CommandID: [String]], CommandID) -> Void) {
        guard let id = list.selected?.id else { return NSSound.beep() }
        edit(&preferences.shortcuts, id)
        refresh()
    }

    private func resetShortcuts() {
        let count = preferences.keymap.changes
        guard count > 0, Self.askReset(count) else { return }
        preferences.shortcuts = [:]
        // 단추가 곧 꺼진다. 초점이 창으로 빠지면 키보드로 이어 갈 곳이 없다.
        if window?.firstResponder === resetAll { window?.makeFirstResponder(list.table) }
        refresh()
    }

    /// 되돌릴 수 없어 묻는다. 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var askReset: (_ count: Int) -> Bool = { count in
        let alert = NSAlert()
        alert.messageText = "변경한 단축키 \(count)개를 기본값으로 복원하겠습니까?"
        alert.informativeText = "직접 지정한 단축키가 모두 삭제됩니다. 이 동작은 취소할 수 없습니다."
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "기본값으로 복원").hasDestructiveAction = true
        return alert.runModal() == .alertSecondButtonReturn
    }

    private func assign() {
        guard let shortcut = recorder.shortcut else { return NSSound.beep() }
        change { Keymap.assign(shortcut, to: $1, in: &$0) }
    }

    private func refresh() {
        list.keymap = preferences.keymap
        recorder.clear()
        explain()
    }

    /// 고른 기능과, 누른 키가 이미 쓰이는지를 말한다.
    private func explain() {
        resetAll.isEnabled = list.keymap.changes > 0
        guard let command = list.selected else { return note.stringValue = "변경할 기능을 선택하고 왼쪽 칸을 클릭한 후 새 단축키를 누르세요. 두 번에 나눠 누르는 단축키도 사용할 수 있습니다." }
        guard let shortcut = recorder.shortcut else { return note.stringValue = "\(command.name): \(list.keymap.shortcuts(of: command.id).map(\.text).joined(separator: ", ").ifEmpty("단축키 없음"))" }
        let rival = list.keymap.rival(of: shortcut).flatMap(CommandTable.find)
        note.stringValue = rival.map { $0.id == command.id ? "이 기능에 이미 지정된 단축키입니다" : "\(shortcut.text)는 이미 ‘\($0.name)’에서 사용 중입니다. 변경하면 기존 단축키는 해제됩니다." } ?? "\(shortcut.text)를 ‘\(command.name)’에 지정합니다"
    }
}

extension String {
    fileprivate func ifEmpty(_ other: String) -> String { isEmpty ? other : self }
}

/// 새 단축키를 받는 칸. 누른 키를 그대로 적고, 이어서 누르면 두 단계 단축키가 된다.
@MainActor
final class ShortcutRecorder: NSView {
    private(set) var shortcut: Shortcut? { didSet { needsDisplay = true; setAccessibilityValue(shortcut?.text) } }
    var onChange: () -> Void = {}

    init() {
        super.init(frame: .zero)
        fixed(width: 132, height: Height.control)
        focusRingType = .exterior
        setAccessibilityElement(true)
        setAccessibilityRole(.textField)
        setAccessibilityLabel("새 단축키")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func becomeFirstResponder() -> Bool { needsDisplay = true; return true }
    override func resignFirstResponder() -> Bool { needsDisplay = true; return true }
    override func mouseDown(with event: NSEvent) { window?.makeFirstResponder(self) }

    func clear() { shortcut = nil }

    override func keyDown(with event: NSEvent) { if !record(event) { super.keyDown(with: event) } }

    /// 메뉴가 먼저 받아 실행하지 않게 여기서 받는다.
    override func performKeyEquivalent(with event: NSEvent) -> Bool { window?.firstResponder === self && record(event) }

    private func record(_ event: NSEvent) -> Bool {
        let stroke = KeyStroke(event)
        // Tab은 앞뒤의 칸으로, ⌫와 ⎋는 비우기다. 첫 키 뒤의 ⎋는 본문에서 그만두기라, 받으면 부를 수 없는 단축키가 된다.
        if stroke.modifiers.subtracting(.shift).isEmpty, stroke.text.hasSuffix("⇥") { return false }
        if stroke.modifiers.isEmpty, stroke.text == "⎋" {
            guard shortcut != nil else { return false }
            clear()
            onChange()
            return true
        }
        if stroke.modifiers.isEmpty, stroke.text == "⌫" { clear(); onChange(); return true }
        guard stroke.isNamed else { return false }
        if let first = shortcut?.strokes, first.count == 1 {
            shortcut = Shortcut(strokes: first + [stroke])
        } else {
            // 첫 키가 글자뿐이면 본문에 그 글자를 넣을 수 없게 된다.
            let isFunction = stroke.text.hasPrefix("F") && stroke.text.count > 1
            guard isFunction || !stroke.modifiers.subtracting(.shift).isEmpty else { return false }
            shortcut = Shortcut(strokes: [stroke])
        }
        onChange()
        return true
    }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control)
        Palette.field.setFill()
        shape.fill()
        Palette.fieldBorder.setStroke()
        shape.stroke()
        let text = NSAttributedString(string: shortcut?.text ?? "누를 키", attributes: [.font: Typeface.body, .foregroundColor: shortcut == nil ? Palette.placeholder : Palette.text])
        text.draw(at: NSPoint(x: (bounds.width - text.size().width) / 2, y: 4))
    }

    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    override var focusRingMaskBounds: NSRect { bounds }
}

/// 화면 구성을 고르는 작은 그림
@MainActor
enum LayoutPicture {
    static func draw(_ layout: ChromeLayout, in rect: CGRect, _ color: NSColor) {
        let screen = CGRect(x: rect.minX + 28, y: rect.minY + 14, width: rect.width - 56, height: 98)
        let frame = NSBezierPath(roundedRect: screen, xRadius: Radius.inner, yRadius: Radius.inner)
        Palette.chrome.setFill()
        frame.fill()
        NSGraphicsContext.saveGraphicsState()
        frame.addClip()
        let head: CGFloat = layout == .ribbon ? 30 : 13
        Palette.desk.setFill()
        CGRect(x: screen.minX + 30, y: screen.minY + head, width: screen.width - 30 - (layout == .compact ? 38 : 0), height: screen.height).fill()
        NSColor.white.setFill()
        let page = CGRect(x: layout == .ribbon ? screen.midX - 16 : screen.midX - 34, y: screen.minY + head + 8, width: 62, height: 80)
        page.fill()
        NSColor(white: 0.72, alpha: 1).setFill()
        for row in 0..<8 { CGRect(x: page.minX + 8, y: page.minY + 9 + CGFloat(row) * 7, width: row % 4 == 3 ? 28 : 46, height: 2).fill() }
        Palette.secondaryText.withAlphaComponent(0.55).setFill()
        for row in 0..<4 { CGRect(x: screen.minX + 6, y: screen.minY + head + 9 + CGFloat(row) * 9, width: row % 2 == 0 ? 18 : 13, height: 2.5).fill() }
        if layout == .ribbon {
            for column in 0..<14 { for row in 0..<2 { NSBezierPath(roundedRect: CGRect(x: screen.minX + 8 + CGFloat(column) * 12.5, y: screen.minY + 11 + CGFloat(row) * 8, width: 8, height: 5), xRadius: 1.5, yRadius: 1.5).fill() } }
        } else {
            for column in 0..<6 { NSBezierPath(roundedRect: CGRect(x: screen.midX - 30 + CGFloat(column) * 11, y: screen.minY + 4, width: 7, height: 5), xRadius: 1.5, yRadius: 1.5).fill() }
            for row in 0..<7 { NSBezierPath(roundedRect: CGRect(x: screen.maxX - 32, y: screen.minY + head + 8 + CGFloat(row) * 11, width: 26, height: 6), xRadius: 1.5, yRadius: 1.5).fill() }
        }
        NSGraphicsContext.restoreGraphicsState()
        Palette.fieldBorder.setStroke()
        frame.stroke()
        let name = NSAttributedString(string: layout == .ribbon ? "리본" : "간결", attributes: [.font: Typeface.strong, .foregroundColor: color])
        name.draw(at: NSPoint(x: rect.midX - name.size().width / 2, y: rect.maxY - 27))
    }
}
