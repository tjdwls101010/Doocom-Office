import AppKit
import DoocomKit

/// 열린 문서를 끌어 옮기는 일. 목록의 줄을 끌거나, 따로 뜬 윈도우의 제목 막대를 끌어 다른 윈도우의 사이드바에 놓는다. 받는 것은 언제나 사이드바다.
@MainActor
enum TabDrag {
    /// 우리만의 형식이다. 본문이나 다른 앱이 파일이나 글로 받지 않는다.
    static let type = NSPasteboard.PasteboardType("\(Brand.current.bundleId).open-document")
    /// 지금 끌고 있는 문서의 윈도우
    private(set) static weak var dragged: NSWindow?
    /// 끌기 시작할 때 포인터가 있던, 윈도우 안의 자리. 떼면 새 윈도우의 같은 자리가 포인터 아래에 온다.
    private static var grip = CGPoint.zero

    // MARK: 줄을 끌 때

    static func begin(_ window: NSWindow, at point: NSPoint) {
        dragged = window
        let frame = (Tabs.all(with: window).first(where: Tabs.isShown) ?? window).frame
        grip = CGPoint(x: point.x - frame.minX, y: point.y - frame.minY)
        // 끄는 동안 문서를 옮기므로 치던 글자를 먼저 넣는다.
        for own in Tabs.all(with: window) { (own.windowController as? DocumentWindowController)?.finishTyping() }
    }

    /// 사이드바에 놓았다. `index`는 끄는 줄까지 센 자리다.
    @discardableResult
    static func drop(into host: NSWindow, at index: Int) -> Bool {
        guard let window = dragged, window.attachedSheet == nil, host.attachedSheet == nil else { return false }
        let group = Tabs.all(with: host)
        if let old = group.firstIndex(of: window) {
            let at = old < index ? index - 1 : index
            if at != old { Tabs.insert(window, at: at, with: host) }
            return true
        }
        Tabs.insert(window, at: index, with: host)
        Tabs.select(window)
        window.makeKeyAndOrderFront(nil)
        return true
    }

    /// 끝났다. 받은 곳이 없고, 두컴의 어느 윈도우도 아닌 곳에 단추를 놓았으면 새 윈도우로 뗀다.
    ///
    /// ⎋로 그만둔 것도 받은 곳이 없다고 온다. 그때는 단추가 아직 눌려 있다.
    static func end(at point: NSPoint, wasTaken: Bool) {
        defer { dragged = nil }
        guard let window = dragged, !wasTaken, !isPressed(), !isEscaping(), !isOverUs(point) else { return }
        Tabs.detach(window, to: CGPoint(x: point.x - grip.x, y: point.y - grip.y), near: point)
    }

    /// 이 자리에서 맨 앞에 보이는 것이 두컴의 윈도우인가. 다른 앱에 가려진 두컴 윈도우 위에 놓은 것은 밖에 놓은 것이다.
    static func isOverUs(_ point: NSPoint) -> Bool { topmost(point, []) != nil }

    // 시험은 이 셋을 바꾼다. 화면이 없어 윈도우의 앞뒤를 물을 수 없다.
    static var isPressed: () -> Bool = { NSEvent.pressedMouseButtons & 1 != 0 }
    static var isEscaping: () -> Bool = { CGEventSource.keyState(.combinedSessionState, key: CGKeyCode(KeyStroke.escape.code)) }
    /// 이 자리에서 맨 앞에 보이는 윈도우. `except`는 없는 것으로 보고, 다른 앱의 것이면 없다. 메뉴 막대와 끌려 다니는 그림은 보통 윈도우의 층이 아니라 세지 않는다.
    static var topmost: (_ point: NSPoint, _ except: [NSWindow]) -> NSWindow? = { point, except in
        // 이 목록의 자리는 첫 화면의 왼쪽 위에서 아래로 잰다.
        let at = CGPoint(x: point.x, y: (NSScreen.screens.first?.frame.maxY ?? 0) - point.y)
        let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
        for own in all where own[kCGWindowLayer as String] as? Int == 0 {
            guard let number = own[kCGWindowNumber as String] as? Int, !except.contains(where: { $0.windowNumber == number }), let bounds = own[kCGWindowBounds as String] as? NSDictionary, CGRect(dictionaryRepresentation: bounds)?.contains(at) == true else { continue }
            return NSApplication.shared.window(withWindowNumber: number)
        }
        return nil
    }

    // MARK: 제목 막대를 끌 때

    private static var follower: Timer?
    private static var target: (controller: DocumentWindowController, since: TimeInterval)?
    /// 이만큼 머물러야 받을 자리를 보인다. 윈도우를 옮기며 지나가는 것은 합치려는 것이 아니다.
    static let dwell: TimeInterval = 0.35

    /// 윈도우가 움직이기 시작했다. macOS는 옮기는 동안 앱에 포인터의 사건을 주지 않으므로 놓을 때까지 스스로 본다.
    static func follow(_ window: NSWindow) {
        guard follower == nil, isPressed(), !window.styleMask.contains(.fullScreen), !Tabs.all(with: window).contains(where: { $0.attachedSheet != nil }) else { return }
        // 가장자리를 끌어 크기를 바꾸는 것은 옮기는 것이 아니다.
        guard !window.inLiveResize else { return }
        let own = Timer(timeInterval: 1 / 30, repeats: true) { [weak window] _ in
            MainActor.assumeIsolated {
                guard let window else { return stop(nil) }
                step(window, at: NSEvent.mouseLocation, now: ProcessInfo.processInfo.systemUptime)
            }
        }
        RunLoop.main.add(own, forMode: .common)
        follower = own
    }

    /// 한 번 본다. 단추를 놓았으면 끝이다.
    static func step(_ window: NSWindow, at point: NSPoint, now: TimeInterval) {
        // ⎋면 그만둔 것이다. 뒤에 놓아도 합치지 않는다.
        if isEscaping() { return stop(window) }
        guard isPressed() else {
            let host = target.flatMap { $0.controller.workspace.sidebar.open.isReceiving ? $0.controller : nil }
            let index = host?.workspace.sidebar.place(atScreen: point)
            stop(window)
            if let host = host?.window, let index { merge(window, into: host, at: index) }
            return
        }
        let over = receiver(at: point, for: window)
        if over !== target?.controller {
            target?.controller.workspace.sidebar.receive(nil)
            target = over.map { ($0, now) }
            window.alphaValue = 1
        }
        guard let target, now - target.since >= dwell else { return }
        target.controller.workspace.sidebar.receive(point)
        // 끄는 윈도우가 받을 자리를 덮는다. 비쳐 보이게 한다.
        window.alphaValue = 0.6
    }

    private static func stop(_ window: NSWindow?) {
        follower?.invalidate()
        target?.controller.workspace.sidebar.receive(nil)
        (follower, target) = (nil, nil)
        window?.alphaValue = 1
    }

    /// 이 자리에서 맨 앞에 있는 다른 두컴 윈도우의 사이드바. 다른 윈도우에 가려진 것은 아니다.
    static func receiver(at point: NSPoint, for window: NSWindow) -> DocumentWindowController? {
        let own = Tabs.all(with: window)
        guard let first = topmost(point, own), Tabs.windows().contains(first), let host = first.windowController as? DocumentWindowController, first.attachedSheet == nil, host.workspace.sidebar.place(atScreen: point) != nil else { return nil }
        return host
    }

    /// 윈도우의 문서를 모두 옮긴다. 탭이 여럿이면 차례대로다.
    private static func merge(_ window: NSWindow, into host: NSWindow, at index: Int) {
        let shown = Tabs.all(with: window).first(where: Tabs.isShown) ?? window
        for (offset, own) in Tabs.all(with: window).enumerated() { Tabs.insert(own, at: index + offset, with: host) }
        Tabs.select(shown)
        shown.makeKeyAndOrderFront(nil)
    }
}
