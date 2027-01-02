import AppKit
import DesignSystem

/// 윈도우의 맨 윗줄: 신호등의 자리, 집, 이 윈도우의 문서들, +. 남는 곳은 윈도우를 옮기는 손잡이다.
///
/// macOS의 탭 막대를 대신하므로 그것이 주던 것을 모두 여기서 한다. 윈도우마다 하나씩 있고, 앞에 보이는 것의 모습을 이어받아(`follow`) 탭을 바꿔도 줄이 움직이지 않는다.
@MainActor
final class TabBarView: NSView {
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
        let shown = Set(widths.places.map(\.index))
        for (index, cell) in cells.enumerated() { cell.isHidden = !shown.contains(index) }
        var frames: [(NSView, CGRect)] = widths.places.map { (cells[$0.index], CGRect(x: start + $0.x, y: y, width: $0.width, height: TabPlate.height)) }
        let end = start + widths.width + (cells.isEmpty ? 0 : Self.gap)
        frames.append((add, CGRect(x: end, y: (Self.height - add.frame.height) / 2, width: add.frame.width, height: add.frame.height)))
        more.isHidden = !widths.hasMore
        more.setFrameOrigin(CGPoint(x: bounds.width - Self.edge - Self.button, y: (Self.height - more.frame.height) / 2))
        // 탭이 생기고 닫히고 자리를 바꿀 때만 움직인다. 처음 놓이는 탭은 제자리에서 나타난다.
        guard isMoving, Self.canMove(self) else { return frames.forEach { $0.0.frame = $0.1 } }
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

    // MARK: 마우스

    /// 단추와 이름 칸이 아니면 모두 줄이 받는다.
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let hit = super.hitTest(point) else { return nil }
        return hit is NSControl || (hit as? NSTextView)?.isFieldEditor == true ? hit : self
    }

    /// 앞에 없는 윈도우의 탭도 첫 누름에 골라진다.
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    private func place(_ event: NSEvent) -> CGPoint { convert(event.locationInWindow, from: nil) }
    private func cell(at point: CGPoint) -> TabCell? { cells.first { !$0.isHidden && $0.frame.contains(point) } }

    override func mouseDown(with event: NSEvent) {
        // 이름을 고치다 줄의 다른 곳을 눌렀으면 바깥을 누른 것이다.
        if naming != nil { onLeave() }
        let point = place(event)
        if home.frame.contains(point) { return onHome() }
        guard let cell = cell(at: point) else {
            // 빈 곳은 제목 막대다.
            return event.clickCount == 2 ? TitleBar.doubleClick(window) : window?.performDrag(with: event) ?? ()
        }
        let id = cell.document.id
        if event.modifierFlags.contains(.command) { return pop(folderMenuOf(id), under: cell) }
        if event.clickCount == 2 { return onRename(id) }
        if id != current { onPick(id) }
    }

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
        guard let window, window.isVisible else { return }
        let at = convert(window.mouseLocationOutsideOfEventStream, from: nil)
        point(at: bounds.contains(at) ? at : nil)
    }

    // MARK: 닫기

    /// 앞의 탭을 닫으면 새로 앞에 온 윈도우의 줄이 문서가 줄었다는 것을 안다. 그래서 줄마다가 아니라 하나다.
    private static var isClosing = false

    /// 마우스로 닫는다. 포인터가 줄을 떠날 때까지 폭이 그대로라, 잇달아 누르면 차례로 닫힌다.
    private func close(_ id: ObjectIdentifier) {
        let chosen = widths.places.first { documents[$0.index].id == current }?.width
        let other = widths.places.first { documents[$0.index].id != current }?.width
        (Self.isClosing, stance.held) = (true, .init(chosen: chosen ?? other ?? TabWidths.most, other: other ?? chosen ?? TabWidths.most))
        onHold(stance.held)
        let isClosed = onClose(id)
        Self.isClosing = false
        // 저장할지 묻는 동안 폭을 잡아 둘 까닭이 없다.
        if !isClosed { onHold(nil) }
    }

    // MARK: 이름 변경

    private(set) var naming: NameField?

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
        guard let focused, let at = stops.firstIndex(of: focused) else { return super.keyDown(with: event) }
        switch event.specialKey {
        case .leftArrow: move(to: at - 1)
        case .rightArrow: move(to: at + 1)
        case .carriageReturn, .enter: act(focused)
        default:
            if event.characters == " " { return act(focused) }
            event.keyCode == KeyStroke.escape.code ? onLeave() : super.keyDown(with: event)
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

    static func doubleClick(_ window: NSWindow?) {
        switch action() {
        case "Minimize": window?.performMiniaturize(nil)
        case "None": break
        // '채우기'를 시키는 공개된 길이 없다. 확대가 가장 가깝다.
        default: window?.performZoom(nil)
        }
    }
}
