import AppKit
import DesignSystem
import UniformTypeIdentifiers

/// 부탁을 적는 판. 위에는 붙은 것의 조각, 가운데는 글, 아래는 모드와 AI와 보내기다.
@MainActor
final class Composer: Plate, NSTextViewDelegate {
    let input: Input
    private let scroll = NSScrollView()
    private let chips = Wrapping()
    private let tools = NSStackView()
    private let button = SendButton()
    private lazy var height = scroll.heightAnchor.constraint(equalToConstant: 22)

    var onSend: (String) -> Void = { _ in }
    var onStop: () -> Void = {}
    var onAttach: (NSView) -> Void = { _ in }
    /// 붙인 폴더의 목록을 띄운다.
    var onFolder: (Int, NSView) -> Void = { _, _ in }
    var onMode: (NSView) -> Void = { _ in }
    var onAgent: (NSView) -> Void = { _ in }
    var onFiles: ([URL]) -> Void = { _ in }
    /// 클립보드에 있던 그림
    var onPicture: (Data) -> Void = { _ in }
    /// 빈 칸에서 ↑를 눌렀다.
    var onUp: () -> Bool = { false }
    /// Esc를 눌렀다.
    var onEscape: () -> Void = {}

    /// 여러 줄을 쓰는 칸. 파일을 붙여 넣거나 놓으면 자료가 된다.
    final class Input: NSTextView {
        var placeholder = "" { didSet { if placeholder != oldValue { needsDisplay = true } } }
        var onFocus: (Bool) -> Void = { _ in }
        var onFiles: ([URL]) -> Void = { _ in }
        var onPicture: (Data) -> Void = { _ in }

        /// 문서의 되돌리기와 섞이면 부탁을 적기만 해도 문서가 고친 것이 되고, ⌘Z가 문서를 되돌린다.
        private let history = UndoManager()
        override var undoManager: UndoManager? { history }
        /// 적던 글이 없으면 ⌘Z는 문서의 것이다. 방금 고친 것을 되돌리려고 누르는 일이 많다.
        func takes(_ command: CommandID) -> Bool { command == "edit.undo" && history.canUndo || command == "edit.redo" && history.canRedo }
        func forgetHistory() { history.removeAllActions() }

        @objc func undo(_ sender: Any?) {
            breakUndoCoalescing()
            history.undo()
        }

        @objc func redo(_ sender: Any?) { history.redo() }

        override func responds(to selector: Selector!) -> Bool {
            switch selector {
            case #selector(undo(_:)): history.canUndo
            case #selector(redo(_:)): history.canRedo
            default: super.responds(to: selector)
            }
        }

        override func becomeFirstResponder() -> Bool {
            let took = super.becomeFirstResponder()
            if took { onFocus(true) }
            return took
        }

        override func resignFirstResponder() -> Bool {
            let left = super.resignFirstResponder()
            if left { onFocus(false) }
            return left
        }

        override func draw(_ dirtyRect: NSRect) {
            super.draw(dirtyRect)
            // 조합 중인 글자도 글이다.
            guard string.isEmpty else { return }
            (placeholder as NSString).draw(at: NSPoint(x: textContainerInset.width, y: textContainerInset.height), withAttributes: [.font: Typeface.writing, .foregroundColor: Palette.placeholder])
        }

        static func files(_ board: NSPasteboard) -> [URL] { board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? [] }

        /// 시험은 이 Mac의 클립보드를 건드리지 않고 이것을 바꾼다.
        static var board = NSPasteboard.general

        override func paste(_ sender: Any?) {
            let own = Self.files(Self.board)
            if !own.isEmpty { return onFiles(own) }
            if let picture = AttachmentReader.picture(on: Self.board) { return onPicture(picture) }
            pasteAsPlainText(sender)
        }

        // 글만 받는 칸이라 AppKit은 그림을 복사했으면 메뉴의 붙이기를 끈다. 그러면 ⌘V도 듣지 않는다.
        private var hasAttachment: Bool { !Self.files(Self.board).isEmpty || AttachmentReader.hasPicture(on: Self.board) }
        override func validateMenuItem(_ item: NSMenuItem) -> Bool { item.action == #selector(paste(_:)) && isEditable && hasAttachment || super.validateMenuItem(item) }
        override func validateUserInterfaceItem(_ item: any NSValidatedUserInterfaceItem) -> Bool { item.action == #selector(paste(_:)) && isEditable && hasAttachment || super.validateUserInterfaceItem(item) }

        override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
            let own = Self.files(sender.draggingPasteboard)
            guard !own.isEmpty else { return super.performDragOperation(sender) }
            onFiles(own)
            return true
        }
    }

    init() {
        let container = NSTextContainer(size: CGSize(width: 260, height: CGFloat.greatestFiniteMagnitude))
        let (manager, storage) = (NSLayoutManager(), NSTextStorage())
        storage.addLayoutManager(manager)
        manager.addTextContainer(container)
        (container.widthTracksTextView, container.lineFragmentPadding) = (true, 0)
        input = Input(frame: CGRect(x: 0, y: 0, width: 260, height: 22), textContainer: container)
        super.init()
        (input.isRichText, input.allowsUndo, input.drawsBackground, input.font, input.textColor, input.insertionPointColor) = (false, true, false, Typeface.writing, Palette.text, Palette.text)
        (input.isVerticallyResizable, input.autoresizingMask, input.textContainerInset, input.isAutomaticQuoteSubstitutionEnabled) = (true, [.width], CGSize(width: 0, height: 2), false)
        input.minSize = CGSize(width: 0, height: 20)
        input.maxSize = CGSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        input.delegate = self
        input.setAccessibilityLabel("요청할 내용")
        input.onFocus = { [weak self] in self?.isRaised = $0 }
        input.onFiles = { [weak self] in self?.onFiles($0) }
        input.onPicture = { [weak self] in self?.onPicture($0) }
        chips.rows = 2
        chips.makeMore = { [weak self] in self?.makeMore($0) ?? NSView() }
        (scroll.documentView, scroll.drawsBackground, scroll.hasVerticalScroller, scroll.autohidesScrollers) = (input, false, false, true)
        button.onPress = { [weak self] in self?.pressed() }
        (tools.orientation, tools.spacing) = (.horizontal, 6)
        for view in [chips, scroll, tools, button] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            chips.topAnchor.constraint(equalTo: topAnchor, constant: Space.small), chips.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.small), chips.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.small),
            scroll.topAnchor.constraint(equalTo: chips.bottomAnchor, constant: 10), scroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 14), scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10), height,
            tools.topAnchor.constraint(equalTo: scroll.bottomAnchor, constant: 10), tools.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6), tools.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Space.small),
            tools.trailingAnchor.constraint(equalTo: button.leadingAnchor, constant: -4),
            button.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.small), button.centerYAnchor.constraint(equalTo: tools.centerYAnchor),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("요청")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func layout() {
        super.layout()
        grow()
    }

    var text: String {
        get { input.string }
        set { input.string = newValue; input.forgetHistory(); changed() }
    }

    struct Shown: Equatable {
        var sight: Assistant.Sight
        /// 문서의 이름과, 저장한 적이 있으면 그 파일
        var document: String
        var file: URL?
        var files: [Assistant.Attached]
        /// 아직 읽고 있는 파일의 이름
        var reading: [String]
        var mode: Assistant.Mode
        var agent: String?
        /// 이름 옆에 놓을 로고의 AI
        var kind: String?
        var isWorking: Bool
        /// 지금 보낼 수 없는 까닭
        var blocked: String?
        var placeholder: String
        var canEdit: Bool
    }
    private var shown: Shown?
    private var detach: (Int) -> Void = { _ in }

    func update(_ own: Shown, dropSight: @escaping @MainActor () -> Void, seeDocument: @escaping @MainActor () -> Void, detach: @escaping @MainActor (Int) -> Void) {
        guard own != shown else { return }
        let old = shown
        (shown, self.detach) = (own, detach)
        input.placeholder = own.placeholder
        if own.sight != old?.sight || own.files != old?.files || own.reading != old?.reading || own.document != old?.document || own.file != old?.file {
            let sight: NSView = switch own.sight {
            case .chosen(let paragraphs): Chip("선택한 글 \(paragraphs.count)문단", icon: .symbol("text.quote"), onClose: dropSight)
            // 저장한 적 없는 문서에는 Finder의 아이콘이 없다. macOS의 빈 종이는 밝은 바탕에 묻힌다.
            case .document: Chip(own.document, icon: own.file == nil ? .symbol("doc.text") : nil, mark: own.file.map { FileMark.painter($0, name: own.document) }, onClose: dropSight)
            case .nothing: Chip("문서 붙이기", icon: .symbol("plus"), onPress: { _ in seeDocument() })
            }
            chips.show([sight] + own.files.map { file in Chip(file.title, mark: FileMark.painter(file.url, name: file.name), opensMenu: file.folder != nil, onPress: { [weak self] chip in if file.folder == nil { self?.preview(file) } else { self?.onFolder(file.id, chip) } }, onClose: { detach(file.id) }) } + own.reading.map { Chip("\($0) 읽는 중", icon: .symbol("hourglass")) })
        }
        if own.mode != old?.mode || own.agent != old?.agent || own.kind != old?.kind || own.canEdit != old?.canEdit {
            let attach = ToolButton("파일이나 폴더 붙이기", icon: .symbol("plus")) { [weak self] in self?.onAttach($0) }
            attach.toolTip = "파일이나 폴더 붙이기"
            attach.takesFocus = true
            let mode = Chip(own.canEdit ? own.mode.name : "질문", icon: .symbol(own.canEdit ? own.mode.icon : Assistant.Mode.ask.icon), opensMenu: own.canEdit, isRound: true, onPress: { [weak self] in self?.onMode($0) })
            mode.toolTip = own.canEdit ? own.mode.told : "배포용 문서에서는 질문만 할 수 있습니다"
            // 모델의 이름이 길어도 지금의 모드는 늘 온전히 보인다.
            mode.setContentCompressionResistancePriority(.required, for: .horizontal)
            mode.setAccessibilityLabel("모드")
            mode.setAccessibilityValue(own.canEdit ? own.mode.name : "질문")
            let agent = Chip(own.agent ?? "AI 선택", mark: AgentMark.painter(own.kind), opensMenu: true, isRound: true, onPress: { [weak self] in self?.onAgent($0) })
            agent.toolTip = "AI와 모델 선택"
            tools.setViews([attach, mode, spacer(), agent], in: .leading)
        }
        changed()
    }

    private func preview(_ file: Assistant.Attached) {
        let files = (shown?.files ?? []).filter { $0.folder == nil }
        Previewer.open(files.map(\.url), files.firstIndex(of: file) ?? 0)
    }

    /// 두 줄을 넘은 것들. 올리면 이름이 보이고, 누르면 하나씩 보거나 뗀다.
    private func makeMore(_ count: Int) -> NSView {
        let hidden = (shown?.files ?? []).suffix(count)
        let chip = Chip("외 \(count)개", opensMenu: true) { [weak self] chip in
            let menu = NSMenu()
            for file in hidden {
                let item = NSMenuItem(title: file.name, action: nil, keyEquivalent: "")
                item.image = FileMark.painter(file.url, name: file.name)(false).map { image in
                    let own = image.copy() as? NSImage
                    own?.size = NSSize(width: 16, height: 16)
                    return own ?? image
                }
                let choices = NSMenu()
                if file.folder == nil { choices.addItem(ClosureItem("확대하여 보기") { self?.preview(file) }) } else { choices.addItem(ClosureItem("파일 선택…") { self?.onFolder(file.id, chip) }) }
                choices.addItem(ClosureItem("제거") { self?.detach(file.id) })
                item.submenu = choices
                menu.addItem(item)
            }
            DocumentWindowController.popUp(menu, NSPoint(x: 0, y: chip.bounds.maxY + 4), chip)
        }
        chip.toolTip = hidden.map(\.name).joined(separator: "\n")
        chip.setAccessibilityHelp(hidden.map(\.name).joined(separator: ", "))
        return chip
    }

    private func changed() {
        button.show(isWorking: shown?.isWorking == true, canSend: shown?.blocked == nil && !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        button.toolTip = shown?.isWorking == true ? "중단(⎋)" : shown?.blocked ?? "보내기(↩)"
        grow()
    }

    private static let tallest: CGFloat = 150

    /// 여덟 줄까지 자라고, 넘으면 칸 안에서 굴린다. 막대는 넘었을 때만 둔다. 막대를 늘 보이는 Mac에서는 막대가 폭을 차지해, 줄이 늘고 칸이 자라면 막대가 사라져 줄이 다시 주는 일이 끝나지 않는다. 그러면 AppKit이 앱을 죽인다.
    private func grow() {
        guard let manager = input.layoutManager, let container = input.textContainer else { return }
        manager.ensureLayout(for: container)
        let needed = max(20, manager.usedRect(for: container).height.rounded(.up)) + 4
        if scroll.hasVerticalScroller != (needed > Self.tallest) { scroll.hasVerticalScroller = needed > Self.tallest }
        let own = min(needed, Self.tallest)
        if height.constant != own { height.constant = own }
    }

    func textDidChange(_ notification: Notification) { changed() }

    private func pressed() { if shown?.isWorking == true { onStop() } else { send() } }

    private func send() {
        guard shown?.blocked == nil, shown?.isWorking != true, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return NSSound.beep() }
        onSend(text)
    }

    /// 조합 중의 Return은 입력기가 글자를 확정하는 데 쓴다. 여기까지 오지 않지만, 오는 입력기도 있어 한 번 더 본다.
    func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(insertNewline(_:)):
            guard !textView.hasMarkedText() else { textView.unmarkText(); return true }
            if NSApplication.shared.currentEvent?.modifierFlags.contains(.shift) == true { textView.insertNewlineIgnoringFieldEditor(nil) } else { send() }
        case #selector(cancelOperation(_:)): onEscape()
        case #selector(moveUp(_:)) where text.isEmpty: return onUp()
        // 이 칸의 탭은 글자가 아니라 다음 칸으로 가는 것이다.
        case #selector(insertTab(_:)): window?.selectNextKeyView(nil)
        case #selector(insertBacktab(_:)): window?.selectPreviousKeyView(nil)
        default: return false
        }
        return true
    }
}

/// 보내기와 멈추기. 같은 자리에서 작아지고 커지며 바뀐다.
@MainActor
final class SendButton: NSButton {
    var onPress: () -> Void = {}
    private(set) var isWorking = false

    init() {
        super.init(frame: .zero)
        (isBordered, title, focusRingType) = (false, "", .exterior)
        setButtonType(.momentaryChange)
        (target, action) = (self, #selector(pressed))
        setAccessibilityLabel("보내기")
        wantsLayer = true
        fixed(width: 28, height: 28)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var acceptsFirstResponder: Bool { isEnabled }
    override var canBecomeKeyView: Bool { isEnabled && !isHiddenOrHasHiddenAncestor }
    override var isFlipped: Bool { true }
    @objc private func pressed() { onPress() }

    func show(isWorking: Bool, canSend: Bool) {
        let isChanged = isWorking != self.isWorking
        self.isWorking = isWorking
        isEnabled = isWorking || canSend
        setAccessibilityLabel(isWorking ? "중단" : "보내기")
        needsDisplay = true
        guard isChanged, window?.isVisible == true, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion, let layer else { return }
        let move = CABasicAnimation(keyPath: "transform")
        // 가운데를 두고 커진다. AppKit의 층은 왼쪽 아래가 기준이다.
        let small = CATransform3DTranslate(CATransform3DMakeScale(0.7, 0.7, 1), bounds.width * 0.214, bounds.height * 0.214, 0)
        (move.fromValue, move.toValue, move.duration, move.timingFunction) = (small, CATransform3DIdentity, 0.2, CAMediaTimingFunction(name: .easeOut))
        layer.add(move, forKey: "swap")
    }

    override func draw(_ dirtyRect: NSRect) {
        (isEnabled ? Palette.text : Palette.hover).setFill()
        NSBezierPath(ovalIn: bounds).fill()
        let color = isEnabled ? Palette.onText : Palette.disabledText
        if isWorking {
            color.setFill()
            NSBezierPath(roundedRect: CGRect(x: bounds.midX - 4.5, y: bounds.midY - 4.5, width: 9, height: 9), xRadius: 2, yRadius: 2).fill()
        } else if let icon = NSImage(systemSymbolName: "arrow.up", accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 12.5, weight: .semibold)) {
            icon.isTemplate = true
            let size = icon.size
            icon.colored(color, in: self).draw(in: CGRect(x: bounds.midX - size.width / 2, y: bounds.midY - size.height / 2, width: size.width, height: size.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
        if isHighlighted { Palette.pressed.setFill(); NSBezierPath(ovalIn: bounds).fill() }
    }

    override func drawFocusRingMask() { NSBezierPath(ovalIn: bounds).fill() }
    override var focusRingMaskBounds: NSRect { bounds }
}

/// 폭이 모자라면 다음 줄로 넘기며 늘어놓는다.
@MainActor
final class Wrapping: NSView {
    private static let gap: CGFloat = 6
    /// 긴 이름 하나가 줄을 다 차지하지 않게 한다. 온전한 이름은 도움말에 있다.
    private static let most: CGFloat = 220
    private var width: CGFloat = 0
    override var isFlipped: Bool { true }

    /// 이만큼의 줄까지만 보인다. 넘치면 뒤의 것들을 숨기고, 숨긴 수를 받아 만든 것을 마지막 자리에 둔다.
    var rows = Int.max
    var makeMore: (Int) -> NSView = { _ in NSView() }
    private var items: [NSView] = []
    private var more: (count: Int, view: NSView)?

    func show(_ views: [NSView]) {
        subviews.forEach { $0.removeFromSuperview() }
        (items, more) = (views, nil)
        for own in views {
            own.translatesAutoresizingMaskIntoConstraints = true
            addSubview(own)
        }
        fold(width > 0 ? width : 300)
        needsLayout = true
        invalidateIntrinsicContentSize()
    }

    private func places(_ sizes: [NSSize], _ width: CGFloat) -> (frames: [CGRect], rows: Int) {
        var (x, y, row): (CGFloat, CGFloat, Int) = (0, 0, 1)
        let frames = sizes.map { own in
            let size = NSSize(width: min(own.width, width, Self.most), height: own.height)
            if x > 0, x + size.width > width { (x, y, row) = (0, y + size.height + Self.gap, row + 1) }
            defer { x += size.width + Self.gap }
            return CGRect(origin: CGPoint(x: x, y: y), size: size)
        }
        return (frames, row)
    }

    private var visible: [NSView] { items.dropLast(more?.count ?? 0) + (more.map { [$0.view] } ?? []) }

    /// 다 들어가지 않으면 몇을 숨길지 정한다.
    private func fold(_ width: CGFloat) {
        let sizes = items.map(\.intrinsicContentSize)
        var count = 0
        if places(sizes, width).rows > rows {
            // 숨긴 수를 적을 자리까지 넣어 본다.
            let room = NSSize(width: 74, height: sizes.first?.height ?? 24)
            count = (1...items.count).first { places(sizes.dropLast($0) + [room], width).rows <= rows } ?? items.count
        }
        guard count != more?.count ?? 0 else { return }
        more?.view.removeFromSuperview()
        more = count == 0 ? nil : (count, makeMore(count))
        if let more {
            more.view.translatesAutoresizingMaskIntoConstraints = true
            addSubview(more.view)
        }
        for (index, own) in items.enumerated() { own.isHidden = index >= items.count - count }
    }

    override func layout() {
        super.layout()
        fold(bounds.width)
        for (own, place) in zip(visible, places(visible.map(\.intrinsicContentSize), bounds.width).frames) { own.frame = place }
        if bounds.width != width {
            width = bounds.width
            invalidateIntrinsicContentSize()
        }
    }

    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: places(visible.map(\.intrinsicContentSize), width > 0 ? width : 300).frames.map(\.maxY).max() ?? 0) }
}
