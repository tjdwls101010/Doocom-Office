import AppKit
import DesignSystem
import UniformTypeIdentifiers

/// 부탁을 적는 판. 위에는 붙은 것의 조각, 가운데는 글, 아래는 모드와 AI와 보내기다.
@MainActor
final class Composer: Plate, NSTextViewDelegate {
    let input: Input
    private let scroll = NSScrollView()
    private let chips = Wrapping()
    /// 파일을 많이 붙이면 석 줄까지만 보이고 그 안에서 굴린다.
    private let chipScroll = NSScrollView()
    private lazy var chipHeight = chipScroll.heightAnchor.constraint(equalToConstant: 24)
    private let tools = NSStackView()
    private let button = SendButton()
    private lazy var height = scroll.heightAnchor.constraint(equalToConstant: 22)

    var onSend: (String) -> Void = { _ in }
    var onStop: () -> Void = {}
    var onAttach: (NSView) -> Void = { _ in }
    var onMode: (NSView) -> Void = { _ in }
    var onAgent: (NSView) -> Void = { _ in }
    var onFiles: ([URL]) -> Void = { _ in }
    /// 빈 칸에서 ↑를 눌렀다.
    var onUp: () -> Bool = { false }
    /// Esc를 눌렀다.
    var onEscape: () -> Void = {}

    /// 여러 줄을 쓰는 칸. 파일을 붙여 넣거나 놓으면 자료가 된다.
    final class Input: NSTextView {
        var placeholder = "" { didSet { if placeholder != oldValue { needsDisplay = true } } }
        var onFocus: (Bool) -> Void = { _ in }
        var onFiles: ([URL]) -> Void = { _ in }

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

        private static func files(_ board: NSPasteboard) -> [URL] { board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? [] }

        override func paste(_ sender: Any?) {
            let own = Self.files(.general)
            if own.isEmpty { pasteAsPlainText(sender) } else { onFiles(own) }
        }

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
        (scroll.documentView, scroll.drawsBackground, scroll.hasVerticalScroller, scroll.autohidesScrollers) = (input, false, true, true)
        button.onPress = { [weak self] in self?.pressed() }
        (tools.orientation, tools.spacing) = (.horizontal, 6)
        let holder = Flipped()
        chips.pin(to: holder)
        holder.translatesAutoresizingMaskIntoConstraints = false
        (chipScroll.documentView, chipScroll.drawsBackground, chipScroll.hasVerticalScroller, chipScroll.autohidesScrollers, chipScroll.scrollerStyle) = (holder, false, true, true, .overlay)
        for view in [chipScroll, scroll, tools, button] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            chipScroll.topAnchor.constraint(equalTo: topAnchor, constant: Space.small), chipScroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.small), chipScroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.small), chipHeight,
            holder.topAnchor.constraint(equalTo: chipScroll.contentView.topAnchor), holder.leadingAnchor.constraint(equalTo: chipScroll.contentView.leadingAnchor), holder.widthAnchor.constraint(equalTo: chipScroll.contentView.widthAnchor),
            scroll.topAnchor.constraint(equalTo: chipScroll.bottomAnchor, constant: 10), scroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 14), scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10), height,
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

    func update(_ own: Shown, dropSight: @escaping @MainActor () -> Void, seeDocument: @escaping @MainActor () -> Void, detach: @escaping @MainActor (Int) -> Void) {
        guard own != shown else { return }
        let old = shown
        shown = own
        input.placeholder = own.placeholder
        if own.sight != old?.sight || own.files != old?.files || own.document != old?.document || own.file != old?.file {
            let sight: NSView = switch own.sight {
            case .chosen(let paragraphs): Chip("고른 글 \(paragraphs.count)문단", icon: .symbol("text.quote"), onClose: dropSight)
            case .document: Chip(own.document, mark: FileMark.painter(own.file, name: own.document), onClose: dropSight)
            case .nothing: Chip("문서 붙이기", icon: .symbol("plus"), onPress: { _ in seeDocument() })
            }
            chips.show([sight] + own.files.map { file in Chip(file.name, mark: FileMark.painter(nil, name: file.name), onClose: { detach(file.id) }) })
        }
        if own.mode != old?.mode || own.agent != old?.agent || own.kind != old?.kind || own.canEdit != old?.canEdit {
            let attach = ToolButton("파일 붙이기", icon: .symbol("plus")) { [weak self] in self?.onAttach($0) }
            attach.toolTip = "파일 붙이기"
            attach.takesFocus = true
            let mode = Chip(own.canEdit ? own.mode.name : "질문", icon: .symbol(own.canEdit ? own.mode.icon : Assistant.Mode.ask.icon), opensMenu: own.canEdit, isRound: true, onPress: { [weak self] in self?.onMode($0) })
            mode.toolTip = own.canEdit ? own.mode.told : "배포용 문서라 답만 할 수 있습니다"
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

    private func changed() {
        button.show(isWorking: shown?.isWorking == true, canSend: shown?.blocked == nil && !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        button.toolTip = shown?.isWorking == true ? "멈추기(⎋)" : shown?.blocked ?? "보내기(↩)"
        grow()
    }

    /// 여덟 줄까지 자라고, 넘으면 칸 안에서 굴린다.
    private func grow() {
        chipHeight.constant = min(max(24, chips.intrinsicContentSize.height), 84)
        guard let manager = input.layoutManager, let container = input.textContainer else { return }
        manager.ensureLayout(for: container)
        height.constant = min(max(20, manager.usedRect(for: container).height.rounded(.up)) + 4, 150)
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
        setAccessibilityLabel(isWorking ? "멈추기" : "보내기")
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

    func show(_ views: [NSView]) {
        subviews.forEach { $0.removeFromSuperview() }
        for own in views {
            own.translatesAutoresizingMaskIntoConstraints = true
            addSubview(own)
        }
        needsLayout = true
        invalidateIntrinsicContentSize()
    }

    private func places(_ width: CGFloat) -> [CGRect] {
        var (x, y): (CGFloat, CGFloat) = (0, 0)
        return subviews.map { own in
            var size = own.intrinsicContentSize
            size.width = min(size.width, width, Self.most)
            if x > 0, x + size.width > width { (x, y) = (0, y + size.height + Self.gap) }
            defer { x += size.width + Self.gap }
            return CGRect(origin: CGPoint(x: x, y: y), size: size)
        }
    }

    override func layout() {
        super.layout()
        for (own, place) in zip(subviews, places(bounds.width)) { own.frame = place }
        if bounds.width != width {
            width = bounds.width
            invalidateIntrinsicContentSize()
        }
    }

    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: places(width > 0 ? width : 300).map(\.maxY).max() ?? 0) }
}

/// Finder에 보이는 파일의 아이콘. 그림을 따로 두지 않고 macOS에서 빌린다.
@MainActor
enum FileMark {
    /// 파일이 있으면 그 파일의 것이고(사람이 바꾼 아이콘도 있다), 없으면 이름의 확장자가 뜻하는 종류의 것이다.
    static func painter(_ file: URL?, name: String) -> @MainActor (_ dark: Bool) -> NSImage? {
        let kind = UTType(filenameExtension: (name as NSString).pathExtension) ?? .data
        let image = file.flatMap { FileManager.default.fileExists(atPath: $0.path) ? NSWorkspace.shared.icon(forFile: $0.path) : nil } ?? NSWorkspace.shared.icon(for: kind)
        return { _ in image }
    }
}
