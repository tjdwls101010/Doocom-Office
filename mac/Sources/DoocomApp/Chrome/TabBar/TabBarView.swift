import AppKit
import DesignSystem

/// 윈도우의 맨 윗줄: 신호등의 자리, 집, 이 윈도우의 문서들, +. 남는 곳은 윈도우를 옮기는 손잡이다.
///
/// macOS의 탭 막대를 대신하므로 그것이 주던 것을 모두 여기서 한다. 윈도우마다 하나씩 있고, 앞에 보이는 것의 모습을 이어받아(`follow`) 탭을 바꿔도 줄이 움직이지 않는다.
@MainActor
final class TabBarView: NSView, TabLanding, NSDraggingSource {
    static let height: CGFloat = 40
    /// 신호등이 차지하는 폭. 전체 화면에서는 신호등이 숨는다.
    private static let (lights, edge): (CGFloat, CGFloat) = (84, Space.medium)
    private static let button: CGFloat = 28
    private static let gap = TabWidths.gap

    private let home = HomeTab()
    private var cells: [TabCell] = []
    private lazy var add = ToolButton("새로운 탭", icon: .symbol("plus")) { [weak self] in self?.onAdd($0) }
    private lazy var more = ToolButton("모든 탭", icon: .symbol("chevron.down")) { [weak self] in self?.openMore($0) }
    private(set) var documents: [OpenDocument] = []
    private(set) var current: ObjectIdentifier?
    private(set) var widths = TabWidths(count: 0, chosen: nil, in: 0, more: 0)

    /// 탭을 바꿔도 이어지는 것
    private struct Stance: Equatable {
        /// 마우스로 닫은 뒤 포인터가 줄을 떠날 때까지 지키는 폭
        var held: TabWidths.Held?
        /// 차례를 건너뛰어 마지막 자리에 놓인 문서
        var guest: ObjectIdentifier?
    }
    private var stance = Stance()

    var onHome: () -> Void = {}
    var onPick: (ObjectIdentifier) -> Void = { _ in }
    /// 닫았으면 참이다. 저장할지 묻고 있거나 취소했으면 거짓이다.
    var onClose: (ObjectIdentifier) -> Bool = { _ in false }
    var onRename: (ObjectIdentifier) -> Void = { _ in }
    var menuOf: (ObjectIdentifier) -> NSMenu? = { _ in nil }
    var folderMenuOf: (ObjectIdentifier) -> NSMenu? = { _ in nil }
    var onAdd: (NSView) -> Void = { _ in }
    /// 함께 묶인 다른 탭의 줄에 지킬 폭을 알린다.
    var onHold: (TabWidths.Held?) -> Void = { _ in }
    /// 이 문서의 윈도우와, 그것이 앞에 보일 때의 줄
    var windowOf: (ObjectIdentifier) -> NSWindow? = { _ in nil }
    var barOf: (ObjectIdentifier) -> TabBarView? = { _ in nil }
    /// 줄 안에서 차례를 바꿨다. 자리는 끄는 것까지 센, 문서들 가운데의 것이다.
    var onMove: (ObjectIdentifier, Int) -> Void = { _, _ in }
    /// 초점이 본문으로 돌아간다.
    var onLeave: () -> Void = {}

    init() {
        super.init(frame: .zero)
        home.onPress = { [weak self] in self?.onHome() }
        add.toolTip = "새 문서 또는 문서 열기"
        for own in [add, more] { own.opensOnPress = true }
        for view in [home, add, more] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = true
            addSubview(view)
        }
        more.isHidden = true
        setAccessibilityElement(true)
        setAccessibilityRole(.tabGroup)
        setAccessibilityLabel("열린 문서")
        registerForDraggedTypes([TabDrag.type])
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeInActiveApp, .inVisibleRect], owner: self))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        Palette.strip.setFill()
        bounds.fill()
    }

    /// 신호등이 숨은 전체 화면이면 탭이 왼쪽 끝으로 간다.
    var hidesLights = false { didSet { if hidesLights != oldValue { needsLayout = true } } }

    // MARK: 문서

    /// 이 윈도우의 문서들과 그 가운데 보이는 것
    func show(_ all: [OpenDocument], current: ObjectIdentifier?) {
        guard documents != all || self.current != current else { return }
        // 글쇠로 닫았으면 폭을 지킬 까닭이 없다.
        if all.count < documents.count, !Self.isClosing { stance.held = nil }
        // 끄는 동안 문서가 닫히거나 열렸다. 비켜선 이웃들의 번호가 더는 맞지 않으므로 끌기를 그만둔다.
        if sliding != nil, documents.map(\.id) != all.map(\.id) { (sliding, hasLetGo) = (nil, true) }
        let moves = self.current == current && documents.map(\.id) != all.map(\.id)
        (documents, self.current) = (all, current)
        home.isChosen = current == nil
        let old = cells
        cells = all.enumerated().map { index, own in
            let cell = old.first { $0.document.id == own.id } ?? TabCell(own) { [weak self] in self?.close(own.id) }
            cell.onPress = { [weak self] in self?.onPick(own.id) }
            cell.show(own, at: index, of: all.count, isChosen: own.id == current)
            if cell.superview == nil { addSubview(cell, positioned: .below, relativeTo: add) }
            return cell
        }
        for own in old where !cells.contains(where: { $0 === own }) { own.removeFromSuperview() }
        if let focused, case .tab(let id) = focused, !all.contains(where: { $0.id == id }) { self.focused = .home }
        if moves { arrange(isMoving: true) } else { needsLayout = true }
    }

    /// 앞에 보이던 탭의 줄과 모습을 맞춘다. 보인 뒤에 맞추면 줄이 움직인다.
    func follow(_ other: TabBarView) {
        (stance, hidesLights) = (other.stance, other.hidesLights)
        needsLayout = true
    }

    func hold(_ held: TabWidths.Held?) {
        guard stance.held != held else { return }
        stance.held = held
        arrange(isMoving: held == nil)
    }

    // MARK: 자리

    private var start: CGFloat { (hidesLights ? Self.edge : Self.lights) + HomeTab.width + Self.gap }
    private var room: CGFloat { max(0, bounds.width - start - Self.gap - Self.button - Self.edge) }
    private var laidOut: CGFloat?

    override func layout() {
        super.layout()
        if let laidOut, laidOut != bounds.width, stance.held != nil { onHold(nil); stance.held = nil }
        laidOut = bounds.width
        arrange(isMoving: false)
    }

    private func arrange(isMoving: Bool) {
        let index = { (id: ObjectIdentifier?) in id.flatMap { id in self.documents.firstIndex { $0.id == id } } }
        let naming = cells.first { $0.naming != nil }
        widths = TabWidths(count: cells.count, chosen: index(current), guest: index(stance.guest), in: room, more: Self.button + Self.gap, naming: naming?.wanted, held: stance.held)
        stance.guest = widths.guest.map { documents[$0].id }
        let y = (Self.height - TabPlate.height) / 2
        home.frame.origin = CGPoint(x: start - Self.gap - HomeTab.width, y: y)
        // 좁아져 줄에서 빠진 탭에 초점이 남으면 화살표가 듣지 않는다.
        if let focused, !stops.contains(focused) { self.focused = current.map(Stop.tab) ?? .home }
        // 끄는 동안의 자리는 끄는 쪽이 정한다.
        if sliding != nil { return }
        let (places, width) = opened ?? (widths.places, widths.width)
        let shown = Set(places.map(\.index))
        for (index, cell) in cells.enumerated() { cell.isHidden = !shown.contains(index) }
        var frames: [(NSView, CGRect)] = places.map { (cells[$0.index], CGRect(x: start + $0.x, y: y, width: $0.width, height: TabPlate.height)) }
        let end = start + width + (cells.isEmpty ? 0 : Self.gap)
        frames.append((add, CGRect(x: end, y: (Self.height - add.frame.height) / 2, width: add.frame.width, height: add.frame.height)))
        more.isHidden = !widths.hasMore
        more.setFrameOrigin(CGPoint(x: bounds.width - Self.edge - Self.button, y: (Self.height - more.frame.height) / 2))
        // 탭이 생기고 닫히고 자리를 바꿀 때만 움직인다.
        if isMoving { move(frames) } else { frames.forEach { $0.0.frame = $0.1 } }
    }

    /// 짧게 옮긴다. 처음 놓이는 탭은 제자리에서 나타난다.
    private func move(_ frames: [(NSView, CGRect)]) {
        guard Self.canMove(self) else { return frames.forEach { $0.0.frame = $0.1 } }
        NSAnimationContext.runAnimationGroup { context in
            (context.duration, context.allowsImplicitAnimation) = (0.15, true)
            for (view, frame) in frames { if view.frame.minX == 0 { view.frame = frame } else { view.animator().frame = frame } }
        }
    }

    /// 시스템의 '동작 줄이기'가 켜져 있거나 창이 화면에 없으면 움직이지 않는다. 시험은 이것을 바꾼다.
    static var canMove: (TabBarView) -> Bool = { $0.window?.isVisible == true && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    /// 줄에서 이 문서의 탭. 넘쳐서 빠졌으면 없다.
    func cell(_ id: ObjectIdentifier) -> TabCell? { cells.first { $0.document.id == id && !$0.isHidden } }

    /// 읽는 차례는 만든 차례가 아니라 놓인 차례다.
    override func accessibilityChildren() -> [Any]? { stops.compactMap(view) }
    override func accessibilityTabs() -> [Any]? { stops.compactMap(view).filter { $0 is TabPlate } }
    override func accessibilityValue() -> Any? { current.map(Stop.tab).flatMap(view) ?? home }

    // MARK: 마우스

    /// 단추와 이름 칸이 아니면 모두 줄이 받는다.
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let hit = super.hitTest(point) else { return nil }
        return hit is NSButton || hit is NSTextField || (hit as? NSTextView)?.isFieldEditor == true ? hit : self
    }

    /// 앞에 없는 윈도우의 탭도 첫 누름에 골라진다.
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    private func place(_ event: NSEvent) -> CGPoint { convert(event.locationInWindow, from: nil) }
    private func cell(at point: CGPoint) -> TabCell? { cells.first { !$0.isHidden && $0.frame.contains(point) } }

    override func mouseDown(with event: NSEvent) {
        let point = place(event)
        let (isHome, cell) = (home.frame.contains(point), cell(at: point))
        // 이름을 고치다 줄의 다른 곳을 눌렀으면 바깥을 누른 것이다. 끝나면 탭의 폭이 바뀌므로, 무엇을 눌렀는지는 그 전에 정한다.
        if naming != nil { onLeave() }
        if isHome {
            home.isPressed = true
            onHome()
            while let next = Self.next(), next.type != .leftMouseUp {}
            return home.isPressed = false
        }
        guard let cell else {
            // 빈 곳은 제목 막대다. 두지 않아도 macOS가 윈도우를 옮기지만, 그때는 움직이기 시작한다는 알림이 없어 다른 윈도우의 줄에 합칠 수 없다(`TabDrag.follow`).
            return TitleBar.press(event, in: window)
        }
        let id = cell.document.id
        if event.modifierFlags.contains(.command) { return pop(folderMenuOf(id), under: cell) }
        // 잇달아 닫다 보면 다른 탭이 포인터 아래로 온다. 같은 탭을 두 번 눌렀을 때만이다.
        defer { Self.pressed = id }
        if event.clickCount == 2, Self.pressed == id { return onRename(id) }
        let before = current
        if id != current { onPick(id) }
        // 뒤의 탭이었으면 이제 다른 윈도우가 앞이다. 같은 누름의 끌기는 앱으로 이어서 오고, 움직일 것은 새로 보이는 줄이다.
        (barOf(id) ?? self).track(id, event, from: point, before: before)
    }

    /// 마지막으로 누른 탭. 첫 누름이 다른 윈도우를 앞으로 꺼내므로 줄마다가 아니라 하나다.
    private static var pressed: ObjectIdentifier?

    override func otherMouseUp(with event: NSEvent) {
        if event.buttonNumber == 2, let cell = cell(at: place(event)) { close(cell.document.id) }
    }

    override func menu(for event: NSEvent) -> NSMenu? { cell(at: place(event)).flatMap { menuOf($0.document.id) } }

    private func pop(_ menu: NSMenu?, under view: NSView) { menu.map { DocumentWindowController.popUp($0, NSPoint(x: 0, y: view.bounds.maxY + 4), view) } }

    override func mouseEntered(with event: NSEvent) { point(at: place(event)) }
    override func mouseMoved(with event: NSEvent) { point(at: place(event)) }
    override func mouseExited(with event: NSEvent) {
        point(at: nil)
        if stance.held != nil { onHold(nil) }
    }

    private func point(at point: CGPoint?) {
        home.isOver = point.map(home.frame.contains) ?? false
        for own in cells { own.isOver = !own.isHidden && point.map(own.frame.contains) ?? false }
    }

    /// 탭이 바뀌면 포인터가 움직이지 않아도 새 줄의 탭 위에 있다.
    func lookForPointer() {
        guard let window else { return }
        let at = convert(window.convertPoint(fromScreen: Self.pointer()), from: nil)
        point(at: bounds.contains(at) ? at : nil)
        layoutSubtreeIfNeeded()
    }

    // MARK: 끌기

    /// 끄는 동안의 다음 사건과 포인터의 자리. 시험은 이것을 바꾼다.
    static var next: () -> NSEvent? = { NSApplication.shared.nextEvent(matching: [.leftMouseDragged, .leftMouseUp, .keyDown], until: .distantFuture, inMode: .eventTracking, dequeue: true) }
    static var pointer: () -> NSPoint = { NSEvent.mouseLocation }
    /// 줄에서 이만큼 벗어나면 떼려는 것이다.
    private static let slack: CGFloat = 16

    /// 줄 안에서 옮기는 중인 탭. `at`은 나머지 가운데 몇째 앞에 있는가다.
    private struct Sliding {
        let id: ObjectIdentifier
        let place: TabWidths.Place
        let others: [TabWidths.Place]
        let origin: Int
        var at: Int
    }
    private var sliding: Sliding?
    private var hasLetGo = false

    /// 누른 탭을 놓을 때까지 따라간다. `point`는 이 줄에서 누른 자리, `before`는 누르기 전에 보던 문서다.
    private func track(_ id: ObjectIdentifier, _ event: NSEvent, from point: CGPoint, before: ObjectIdentifier?) {
        guard let window, window.attachedSheet == nil else { return }
        let start = Self.pointer()
        hasLetGo = false
        cell(id)?.isPressed = true
        defer { cells.forEach { $0.isPressed = false } }
        // 놓을 때까지의 움직임은 버린다.
        func drain(_ last: NSEvent) { if last.type != .leftMouseUp { while let rest = Self.next(), rest.type != .leftMouseUp {} } }
        while let next = Self.next() {
            if hasLetGo { return drain(next) }
            let at = Self.pointer()
            switch next.type {
            case .leftMouseUp: return endSlide(isDone: true)
            case .keyDown where next.keyCode == KeyStroke.escape.code:
                let hadMoved = sliding != nil
                endSlide(isDone: false)
                // 끌려고 누르느라 보게 된 것이다. 보던 문서로 돌아간다.
                if hadMoved, let before, before != id { onPick(before) }
                return drain(next)
            case .leftMouseDragged:
                if sliding == nil {
                    guard hypot(at.x - start.x, at.y - start.y) > 3 else { continue }
                    // 하나뿐이면 뗄 것이 없다. 윈도우를 옮긴다.
                    if documents.count < 2 { return TitleBar.press(event, in: window) }
                    startSlide(id)
                }
                let here = convert(window.convertPoint(fromScreen: at), from: nil)
                if !bounds.insetBy(dx: -Self.slack, dy: -Self.slack).contains(here) {
                    let inside = point.x - self.start - (sliding?.place.x ?? 0)
                    endSlide(isDone: false)
                    return lift(id, at: at, holding: inside, next, before: before)
                }
                slide(by: at.x - start.x)
            default: continue
            }
        }
        endSlide(isDone: false)
    }

    private func startSlide(_ id: ObjectIdentifier) {
        if stance.held != nil {
            onHold(nil)
            arrange(isMoving: false)
        }
        guard let cell = cell(id), let at = widths.places.firstIndex(where: { documents[$0.index].id == id }) else { return }
        let others = widths.places.enumerated().filter { $0.offset != at }.map(\.element)
        sliding = Sliding(id: id, place: widths.places[at], others: others, origin: at, at: at)
        // 이웃의 위로 지나간다.
        addSubview(cell)
    }

    /// 잡은 탭은 포인터를 따라 옆으로만 움직이고, 이웃이 비켜선다. 집의 앞으로는 가지 못한다.
    private func slide(by distance: CGFloat) {
        guard var own = sliding, let cell = cell(own.id) else { return }
        let x = max(0, min(own.place.x + distance, widths.width - own.place.width))
        // 가는 쪽의 끝이 이웃의 가운데를 넘으면 자리를 바꾼다.
        let at = own.others.enumerated().filter { index, other in index < own.origin ? x >= other.x + other.width / 2 : x + own.place.width > other.x + other.width / 2 }.count
        cell.setFrameOrigin(CGPoint(x: start + x, y: cell.frame.minY))
        guard at != own.at else { return }
        own.at = at
        sliding = own
        var left: CGFloat = 0
        var frames: [(NSView, CGRect)] = []
        for (index, other) in own.others.enumerated() {
            if index == at { left += own.place.width + Self.gap }
            frames.append((cells[other.index], CGRect(x: start + left, y: cell.frame.minY, width: other.width, height: TabPlate.height)))
            left += other.width + Self.gap
        }
        move(frames)
    }

    private func endSlide(isDone: Bool) {
        guard let own = sliding else { return }
        sliding = nil
        if isDone, own.at != own.origin, !own.others.isEmpty { onMove(own.id, own.at == 0 ? own.others[0].index : own.others[own.at - 1].index + 1) }
        arrange(isMoving: true)
    }

    /// 줄 밖으로 나갔다. 여기서부터는 macOS의 끌기다. 포인터가 앱의 밖으로 나가도 이어진다.
    private func lift(_ id: ObjectIdentifier, at point: NSPoint, holding inside: CGFloat, _ event: NSEvent, before: ObjectIdentifier?) {
        guard let target = windowOf(id), let window, let picture = Self.picture(of: target) else { return }
        // 떼면 새 윈도우의 첫 탭이 포인터 아래에 온다.
        TabDrag.begin(target, at: NSPoint(x: target.frame.minX + Self.lights + HomeTab.width + Self.gap + inside, y: target.frame.maxY - Self.height / 2), from: before.flatMap(windowOf))
        let own = NSPasteboardItem()
        own.setString("\(target.windowNumber)", forType: TabDrag.type)
        let item = NSDraggingItem(pasteboardWriter: own)
        let here = convert(window.convertPoint(fromScreen: point), from: nil)
        item.setDraggingFrame(CGRect(origin: CGPoint(x: here.x - 48, y: here.y - 10), size: picture.size), contents: picture)
        // 사건은 처음 누른 윈도우의 것일 수 있다. 끌기는 지금 앞에 있는 이 윈도우에서 시작한다.
        guard let begins = NSEvent.mouseEvent(with: .leftMouseDragged, location: window.convertPoint(fromScreen: point), modifierFlags: [], timestamp: event.timestamp, windowNumber: window.windowNumber, context: nil, eventNumber: event.eventNumber, clickCount: 1, pressure: 1) else { return }
        cell(id)?.alphaValue = 0.35
        let session = beginDraggingSession(with: [item], event: begins, source: self)
        // 떼면 그 자리에 윈도우가 생긴다. 돌아가는 그림이 있으면 되돌아온 것처럼 보인다.
        session.animatesToStartingPositionsOnCancelOrFail = false
    }

    /// 끌리는 동안 보이는 그 문서의 작은 윈도우
    private static func picture(of window: NSWindow) -> NSImage? {
        guard let view = window.contentView, view.bounds.width > 0, let map = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return nil }
        view.cacheDisplay(in: view.bounds, to: map)
        let size = CGSize(width: 240, height: (240 * view.bounds.height / view.bounds.width).rounded())
        return NSImage(size: size, flipped: false) { rect in
            NSBezierPath(roundedRect: rect, xRadius: Radius.chip, yRadius: Radius.chip).addClip()
            NSGraphicsContext.current?.imageInterpolation = .high
            map.draw(in: rect, from: .zero, operation: .sourceOver, fraction: 0.92, respectFlipped: false, hints: nil)
            return true
        }
    }

    func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation { context == .withinApplication ? .move : [] }
    func draggingSession(_ session: NSDraggingSession, endedAt screenPoint: NSPoint, operation: NSDragOperation) {
        for own in cells { own.alphaValue = 1 }
        TabDrag.end(at: screenPoint, wasTaken: operation != [])
    }

    // MARK: 끌어 온 탭을 받기

    /// 끌어 온 것이 들어갈 자리. 거기에 빈칸이 벌어진다.
    private var slot: Int? { didSet { if slot != oldValue { arrange(isMoving: true) } } }
    var isReceiving: Bool { slot != nil }

    /// 빈칸을 벌린 자리들. 들어온 것이 고른 탭이 되므로 그만큼 넓다.
    private var opened: ([TabWidths.Place], CGFloat)? {
        guard let slot else { return nil }
        let guest = widths.guest.map { $0 < slot ? $0 : $0 + 1 }
        let own = TabWidths(count: cells.count + 1, chosen: slot, guest: guest, in: room, more: Self.button + Self.gap)
        return (own.places.filter { $0.index != slot }.map { .init(index: $0.index < slot ? $0.index : $0.index - 1, x: $0.x, width: $0.width) }, own.width)
    }

    /// 탭의 왼쪽 절반이면 그 앞이고 오른쪽 절반이면 그 뒤다. 탭의 밖이면 줄에서 넘친 것까지 지나 맨 뒤다. 벌어진 빈칸 때문에 자리가 흔들리지 않게 벌리기 전의 자리로 본다.
    func place(atScreen point: NSPoint) -> Int? {
        guard let window, !isHiddenOrHasHiddenAncestor else { return nil }
        let here = convert(window.convertPoint(fromScreen: point), from: nil)
        guard bounds.contains(here) else { return nil }
        if let last = widths.places.last, here.x > start + last.x + last.width { return documents.count }
        let before = widths.places.filter { start + $0.x + $0.width / 2 < here.x }
        return before.last.map { $0.index + 1 } ?? 0
    }

    func receive(_ point: NSPoint?) { slot = point.flatMap(place(atScreen:)) }

    private func spot(of sender: any NSDraggingInfo) -> NSPoint? { TabDrag.dragged == nil ? nil : window?.convertPoint(toScreen: sender.draggingLocation) }
    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { draggingUpdated(sender) }
    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation {
        guard let point = spot(of: sender), window?.attachedSheet == nil else { return [] }
        receive(point)
        return .move
    }
    override func draggingExited(_ sender: (any NSDraggingInfo)?) { receive(nil) }
    override func draggingEnded(_ sender: any NSDraggingInfo) { receive(nil) }
    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        guard let index = spot(of: sender).flatMap(place(atScreen:)), let window else { return false }
        receive(nil)
        return TabDrag.drop(into: window, at: index)
    }

    // MARK: 닫기

    /// 앞의 탭을 닫으면 새로 앞에 온 윈도우의 줄이 문서가 줄었다는 것을 안다. 그래서 줄마다가 아니라 하나다.
    private static var isClosing = false

    /// 마우스로 닫는다. 포인터가 줄을 떠날 때까지 폭이 그대로라, 잇달아 누르면 차례로 닫힌다.
    private func close(_ id: ObjectIdentifier) {
        let chosen = widths.places.first { documents[$0.index].id == current }?.width
        let other = widths.places.first { documents[$0.index].id != current }?.width
        // 화면을 읽어 주는 기능으로 닫았으면 포인터가 줄에 없다. 지키면 떠날 때가 오지 않아 좁은 채 남는다.
        let isOver = window.map { bounds.contains(convert($0.convertPoint(fromScreen: Self.pointer()), from: nil)) } ?? false
        (Self.isClosing, stance.held) = (true, isOver ? .init(chosen: chosen ?? other ?? TabWidths.most, other: other ?? chosen ?? TabWidths.most) : nil)
        onHold(stance.held)
        let isClosed = onClose(id)
        Self.isClosing = false
        // 저장할지 묻는 동안 폭을 잡아 둘 까닭이 없다.
        if !isClosed { return onHold(nil) }
        // 포인터가 가만히 있어도 다음 탭의 닫기가 나온다.
        arrange(isMoving: false)
        lookForPointer()
    }

    // MARK: 이름 변경

    private(set) var naming: NameField?

    /// 이 문서를 떠나거나 닫는다. 바깥을 누른 것처럼, 친 이름으로 바꾼다.
    func finishNaming() { naming?.finish() }

    /// 이 탭에서 이름을 고친다. 저마다의 뜻은 `NameField`와 같다.
    func rename(_ id: ObjectIdentifier, _ file: FileRename, commit: @escaping (String) -> Bool, onEnd: @escaping (_ hadFocus: Bool) -> Void) -> Bool {
        guard naming == nil, let cell = cell(id) else { return false }
        let own = cell.startNaming(file.name, suffix: file.suffix, commit: commit) { [weak self] hadFocus in
            self?.naming = nil
            self?.arrange(isMoving: true)
            onEnd(hadFocus)
        }
        naming = own
        own.onChange = { [weak self, weak cell] in
            self?.arrange(isMoving: false)
            cell?.layout()
        }
        arrange(isMoving: false)
        cell.layout()
        own.select()
        return true
    }

    // MARK: 모든 탭

    private func openMore(_ button: NSView) { pop(moreMenu, under: button) }

    /// 이 윈도우의 문서 모두. 줄에 보이는 것도 있다.
    var moreMenu: NSMenu {
        let menu = NSMenu()
        for own in documents {
            let item = ActItem(own.name + (own.hint.map { " (\($0))" } ?? "")) { [weak self] in self?.onPick(own.id) }
            item.state = own.id == current ? .on : .off
            item.toolTip = own.detail
            item.badge = own.mark.map { NSMenuItemBadge(string: $0.told) }
            menu.addItem(item)
        }
        return menu
    }

    // MARK: 글쇠

    private enum Stop: Equatable { case home, tab(ObjectIdentifier), add, more }
    private var focused: Stop? { didSet { if focused != oldValue { noteFocusRingMaskChanged() } } }
    private var isTaking = false
    private var stops: [Stop] { [.home] + widths.places.map { .tab(documents[$0.index].id) } + [.add] + (widths.hasMore ? [.more] : []) }
    private func view(_ stop: Stop) -> NSView? { switch stop { case .home: home; case .tab(let id): cell(id); case .add: add; case .more: more } }

    /// 영역을 도는 글쇠로 왔다. 지금 탭에서 시작한다.
    func takeFocus() {
        isTaking = true
        focused = current.map(Stop.tab) ?? .home
        window?.makeFirstResponder(self)
        isTaking = false
    }

    override var acceptsFirstResponder: Bool { isTaking }
    override func resignFirstResponder() -> Bool {
        focused = nil
        return super.resignFirstResponder()
    }
    override var focusRingType: NSFocusRingType { get { .exterior } set {} }
    override var focusRingMaskBounds: NSRect { focused.flatMap(view)?.frame ?? .zero }
    override func drawFocusRingMask() { NSBezierPath(roundedRect: focusRingMaskBounds, xRadius: TabPlate.radius, yRadius: TabPlate.radius).fill() }
    override var accessibilityFocusedUIElement: Any? { focused.flatMap { view($0) } ?? self }

    override func keyDown(with event: NSEvent) {
        if event.keyCode == KeyStroke.escape.code { return onLeave() }
        guard let focused, let at = stops.firstIndex(of: focused) else { return super.keyDown(with: event) }
        switch event.specialKey {
        case .leftArrow: move(to: at - 1)
        case .rightArrow: move(to: at + 1)
        case .carriageReturn, .enter: act(focused)
        default:
            event.characters == " " ? act(focused) : super.keyDown(with: event)
        }
    }

    private func act(_ stop: Stop) {
        switch stop {
        case .home: onHome()
        case .tab(let id): id == current ? onLeave() : onPick(id)
        case .add: onAdd(add)
        case .more: openMore(more)
        }
    }

    private func move(to index: Int) {
        guard stops.indices.contains(index) else { return NSSound.beep() }
        focused = stops[index]
        view(stops[index]).map { NSAccessibility.post(element: $0, notification: .focusedUIElementChanged) }
    }
}

/// 제목 막대의 빈 곳을 두 번 누르면 하는 일. 시스템 설정의 '윈도우 제목 막대를 이중 클릭하여'를 따른다.
@MainActor
enum TitleBar {
    /// 시험은 이 Mac의 설정 대신 이것을 바꾼다.
    static var action: () -> String? = { UserDefaults.standard.string(forKey: "AppleActionOnDoubleClick") }

    /// 빈 곳을 눌렀다. 누른 채 끌면 윈도우를 옮긴다.
    static func press(_ event: NSEvent, in window: NSWindow?) {
        guard let window, !window.styleMask.contains(.fullScreen) else { return }
        event.clickCount == 2 ? doubleClick(window) : window.performDrag(with: event)
    }

    static func doubleClick(_ window: NSWindow?) {
        switch action() {
        case "Minimize": window?.performMiniaturize(nil)
        case "None": break
        // '확대'와 '채우기'. 채우기를 시키는 공개된 길은 없지만, 이 윈도우의 확대는 화면을 꽉 채우고 다시 누르면 돌아온다.
        default: window?.performZoom(nil)
        }
    }
}
