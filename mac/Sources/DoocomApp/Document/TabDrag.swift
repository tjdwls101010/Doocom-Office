import AppKit
import DoocomKit

/// 열린 문서를 끌어 옮기는 일. 탭을 끌거나, 따로 뜬 윈도우의 맨 윗줄의 빈 곳을 끌어 다른 윈도우의 탭 줄에 놓는다. 받는 것은 언제나 탭 줄이다.
@MainActor
enum TabDrag {
    /// 우리만의 형식이다. 본문이나 다른 앱이 파일이나 글로 받지 않는다.
    static let type = NSPasteboard.PasteboardType("\(Brand.current.bundleId).open-document")
    /// 지금 끌고 있는 문서의 윈도우
    private(set) static weak var dragged: NSWindow?
    /// 끌기 시작할 때 포인터가 있던, 윈도우의 왼쪽 위에서 잰 자리. 떼면 새 윈도우의 같은 자리가 포인터 아래에 온다. 전체 화면에서 떼면 높이가 달라지므로 위에서 잰다.
    private static var grip = CGPoint.zero
    /// 끌려고 누르기 전에 보던 문서의 윈도우
    private static weak var before: NSWindow?

    // MARK: 탭을 끌 때

    static func begin(_ window: NSWindow, at point: NSPoint, from before: NSWindow? = nil) {
        (dragged, self.before) = (window, before)
        let frame = (Tabs.all(with: window).first(where: Tabs.isShown) ?? window).frame
        grip = CGPoint(x: point.x - frame.minX, y: frame.maxY - point.y)
        // 끄는 동안 문서를 옮기므로 치던 글자를 먼저 넣는다.
        for own in Tabs.all(with: window) { own.member?.finishTyping() }
    }

    /// 탭을 받는 곳에 놓았다. `index`는 끄는 것까지 센, 문서들 가운데의 자리다.
    @discardableResult
    static func drop(into host: NSWindow, at index: Int) -> Bool {
        // 끄는 동안 어느 쪽이든 닫혔을 수 있다.
        guard let window = dragged, Set([window, host]).isSubset(of: Tabs.members()), window.attachedSheet == nil, host.attachedSheet == nil else { return false }
        let (group, index) = (Tabs.all(with: host), Tabs.place(amongDocuments: index, with: host))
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
    /// ⎋로 그만둔 것도 받은 곳이 없다고 온다. 그때는 단추가 아직 눌려 있다. 전체 화면은 그 화면이 모두 두컴의 윈도우라, 줄 밖에 놓았으면 떼려는 것이다.
    static func end(at point: NSPoint, wasTaken: Bool) {
        defer { (dragged, before) = (nil, nil) }
        if !wasTaken, isPressed() || isEscaping(), let window = dragged, let before, Tabs.all(with: window).contains(before) { Tabs.select(before) }
        guard let window = dragged, Tabs.members().contains(window), !wasTaken, !isPressed(), !isEscaping(), !isOverUs(point) || Tabs.all(with: window).contains(where: { $0.styleMask.contains(.fullScreen) }) else { return }
        Tabs.detach(window, to: CGPoint(x: point.x - grip.x, y: point.y + grip.y), near: point)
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

    // MARK: 윈도우를 끌 때

    private static var follower: Timer?
    private static var target: (member: any TabMember, since: TimeInterval)?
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
            let host = target.flatMap { $0.member.landing?.isReceiving == true ? $0.member : nil }
            let index = host?.landing?.place(atScreen: point)
            stop(window)
            // 마지막으로 본 뒤에 어느 쪽이든 닫히거나 시트가 붙었을 수 있다.
            let all = Tabs.members()
            if let host = host?.window, let index, all.contains(host), all.contains(window), Tabs.isShown(host), !(Tabs.all(with: window) + [host]).contains(where: { $0.attachedSheet != nil }) { merge(window, into: host, at: index) }
            return
        }
        let over = receiver(at: point, for: window)
        if over !== target?.member {
            target?.member.landing?.receive(nil)
            target = over.map { ($0, now) }
            window.alphaValue = 1
        }
        guard let target, now - target.since >= dwell else { return }
        target.member.landing?.receive(point)
        // 끄는 윈도우가 받을 자리를 덮는다. 비쳐 보이게 한다.
        window.alphaValue = 0.6
    }

    private static func stop(_ window: NSWindow?) {
        follower?.invalidate()
        target?.member.landing?.receive(nil)
        (follower, target) = (nil, nil)
        window?.alphaValue = 1
    }

    /// 이 자리에 탭을 받을 곳이 있는, 맨 앞의 다른 두컴 윈도우. 다른 윈도우에 가려진 것은 아니다.
    static func receiver(at point: NSPoint, for window: NSWindow) -> (any TabMember)? {
        let own = Tabs.all(with: window)
        guard let first = topmost(point, own), Tabs.members().contains(first), let host = first.member, first.attachedSheet == nil, host.landing?.place(atScreen: point) != nil else { return nil }
        return host
    }

    /// 윈도우의 문서를 모두 옮긴다. 탭이 여럿이면 차례대로다.
    private static func merge(_ window: NSWindow, into host: NSWindow, at index: Int) {
        let (shown, index) = (Tabs.all(with: window).first(where: Tabs.isShown) ?? window, Tabs.place(amongDocuments: index, with: host))
        for (offset, own) in Tabs.all(with: window).enumerated() { Tabs.insert(own, at: index + offset, with: host) }
        Tabs.select(shown)
        shown.makeKeyAndOrderFront(nil)
    }
}
