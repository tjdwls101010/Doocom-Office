import AppKit
import DesignSystem

/// 이 문서의 지난 대화들. 대화 자리에 놓이고, 하나를 고르거나 Esc를 누르면 대화로 돌아간다.
@MainActor
final class RecordList: NSView {
    private let list = NSStackView()
    private let scroll = NSScrollView()
    private lazy var back = ToolButton("지난 대화", icon: .symbol("chevron.left"), look: .named) { [weak self] _ in self?.onClose() }
    private let nothing = Label("보관한 대화가 없습니다", Typeface.body, Palette.secondaryText)
    private var shown: [AssistRecord]?

    var onOpen: (AssistRecord) -> Void = { _ in }
    var onDelete: (AssistRecord) -> Void = { _ in }
    var onClose: () -> Void = {}
    var first: NSView { list.arrangedSubviews.first ?? back }

    init() {
        super.init(frame: .zero)
        (list.orientation, list.spacing, list.alignment) = (.vertical, 2, .leading)
        let holder = Flipped()
        list.pin(to: holder, insets: NSEdgeInsets(top: 0, left: 0, bottom: 12, right: 0))
        (scroll.documentView, scroll.drawsBackground, scroll.hasVerticalScroller, scroll.autohidesScrollers) = (holder, false, true, true)
        holder.translatesAutoresizingMaskIntoConstraints = false
        (back.takesFocus, back.toolTip) = (true, "대화로 돌아가기(⎋)")
        back.setAccessibilityLabel("지난 대화 닫기")
        for view in [back, scroll, nothing] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            back.topAnchor.constraint(equalTo: topAnchor), back.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.topAnchor.constraint(equalTo: back.bottomAnchor, constant: 10), scroll.leadingAnchor.constraint(equalTo: leadingAnchor), scroll.trailingAnchor.constraint(equalTo: trailingAnchor), scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
            holder.topAnchor.constraint(equalTo: scroll.contentView.topAnchor), holder.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor), holder.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
            nothing.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8), nothing.topAnchor.constraint(equalTo: scroll.topAnchor, constant: 6),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.list)
        setAccessibilityLabel("지난 대화")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    func update(_ records: [AssistRecord]) {
        guard records != shown else { return }
        shown = records
        // 지운 줄에 초점이 있었으면 그 자리에 온 줄이 이어 받는다.
        let focused = list.arrangedSubviews.firstIndex { FocusOrder.holds($0, in: window) }
        list.arrangedSubviews.forEach { $0.removeFromSuperview() }
        nothing.isHidden = !records.isEmpty
        for (index, record) in records.enumerated() {
            let own = RecordRow(record)
            own.onPress = { [weak self] in self?.onOpen(record) }
            own.onDelete = { [weak self] in self?.onDelete(record) }
            own.onMove = { [weak self] way in
                guard let self, list.arrangedSubviews.indices.contains(index + way) else { return NSSound.beep() }
                window?.makeFirstResponder(list.arrangedSubviews[index + way])
            }
            list.addArrangedSubview(own)
            own.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true
        }
        if let focused { window?.makeFirstResponder(records.isEmpty ? back : list.arrangedSubviews[min(focused, records.count - 1)]) }
    }

    override func cancelOperation(_ sender: Any?) { onClose() }
}

/// 지난 대화 하나: 처음 한 부탁과 때, 지우기
@MainActor
final class RecordRow: NSView {
    private var isHovering = false { didSet { if isHovering != oldValue { needsDisplay = true } } }
    var onPress: () -> Void = {}
    var onDelete: () -> Void = {}
    var onMove: (Int) -> Void = { _ in }

    init(_ record: AssistRecord) {
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        focusRingType = .exterior
        let title = Label(record.title, NSFont.systemFont(ofSize: 13, weight: .medium))
        let when = Label(Self.when(record.changed), Typeface.label, Palette.secondaryText)
        let close = CloseMark("지우기") { [weak self] in self?.onDelete() }
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        for view in [title, when, close] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            title.topAnchor.constraint(equalTo: topAnchor, constant: 7), title.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8), title.trailingAnchor.constraint(lessThanOrEqualTo: close.leadingAnchor, constant: -6),
            when.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 1), when.leadingAnchor.constraint(equalTo: title.leadingAnchor), when.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -7),
            close.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6), close.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        setAccessibilityLabel("\(record.title), \(Self.when(record.changed))")
        setAccessibilityCustomActions([NSAccessibilityCustomAction(name: "지우기") { [weak self] in self?.onDelete(); return true }])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    static func when(_ date: Date, now: Date = .now, calendar: Calendar = .current) -> String {
        let style = Date.FormatStyle(locale: Locale(identifier: "ko_KR"), calendar: calendar, timeZone: calendar.timeZone)
        if calendar.isDate(date, inSameDayAs: now) { return "오늘 " + date.formatted(style.hour().minute()) }
        if let yesterday = calendar.date(byAdding: .day, value: -1, to: now), calendar.isDate(date, inSameDayAs: yesterday) { return "어제 " + date.formatted(style.hour().minute()) }
        return calendar.isDate(date, equalTo: now, toGranularity: .year) ? date.formatted(style.month().day()) : date.formatted(style.year().month().day())
    }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { !isHiddenOrHasHiddenAncestor }

    override func draw(_ dirtyRect: NSRect) {
        guard isHovering else { return }
        Palette.hover.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: Radius.chip, yRadius: Radius.chip).fill()
    }

    override func hitTest(_ point: NSPoint) -> NSView? { super.hitTest(point).map { $0 is CloseMark ? $0 : self } }
    override func mouseDown(with event: NSEvent) { onPress() }
    override func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: onMove(-1)
        case .downArrow: onMove(1)
        case .carriageReturn, .enter: onPress()
        case .delete, .deleteForward, .backspace: onDelete()
        case _ where event.charactersIgnoringModifiers == " ": onPress()
        default: super.keyDown(with: event)
        }
    }
    override func accessibilityPerformPress() -> Bool { onPress(); return true }
    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.chip, yRadius: Radius.chip).fill() }
    override var focusRingMaskBounds: NSRect { bounds }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect], owner: self))
    }
    override func mouseEntered(with event: NSEvent) { isHovering = true }
    override func mouseExited(with event: NSEvent) { isHovering = false }
}
