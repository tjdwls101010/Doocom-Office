import AppKit

/// 윈도우를 탭으로 묶고 푸는 일. 묶음과 차례와 고른 탭은 macOS의 탭 묶음이 쥐고, 문서마다 윈도우와 컨트롤러가 하나인 것은 그대로다. 탭이 되는 것은 `TabMember`이고, 문서가 아닌 것도 있다.
///
/// 뒤의 탭도 `isVisible`이 참일 수 있다. 앞에 보이는 문서인지는 `isShown`으로 묻는다.
@MainActor
enum Tabs {
    /// 문서의 윈도우들. 연 차례다. 시험은 이것과 `others`와 `candidates`와 `standing`을 바꾼다.
    static var windows: () -> [NSWindow] = { NSDocumentController.shared.documents.flatMap(\.windowControllers).compactMap { $0 is any TabMember ? $0.window : nil } }

    /// 문서가 아닌 구성원의 윈도우들. 닫은 것은 여기서도 빠져야 한다. 남아 있으면 기다리던 새 문서가 보이지 않는 윈도우에 붙는다.
    static var others: () -> [NSWindow] = { [] }

    /// 탭이 될 수 있는 윈도우 모두. 새 탭을 받는 것도, 묶음을 이루는 것도 이 가운데 있다.
    static func members() -> [NSWindow] { windows() + others() }

    /// 마지막에 쓴 윈도우. 앱이 뒤에 있으면 `mainWindow`가 없어, 이것이 없으면 다른 데스크탑의 어느 것을 쓰고 있었는지 모른다.
    static weak var last: NSWindow?

    /// 새 탭을 받을 만한 차례로 놓은 윈도우들
    static var candidates: () -> [NSWindow] = {
        let app = NSApplication.shared
        return [app.mainWindow, last].compactMap { $0 } + app.orderedWindows
    }

    /// 윈도우가 새 탭을 받을 수 있는지를 정하는 것들. 시험의 윈도우는 화면에 없어 물으면 모두 거짓이다.
    struct Standing { var isMember = true, isVisible = true, isMiniaturized = false, isHere = true }
    static var standing: (NSWindow) -> Standing = { Standing(isMember: $0.member != nil, isVisible: $0.isVisible, isMiniaturized: $0.isMiniaturized, isHere: $0.isOnActiveSpace) }

    /// 지금 데스크탑에서 맨 앞의 윈도우
    static var front: NSWindow? { host { $0.isHere } }

    /// 새로 연 문서를 탭으로 받을 윈도우. 다른 데스크탑에 있어도 된다. Dock에 줄여 둔 것은 받지 않는다.
    static var receiver: NSWindow? { host { _ in true } }

    private static func host(where fits: (Standing) -> Bool) -> NSWindow? {
        candidates().first {
            let own = standing($0)
            return own.isMember && own.isVisible && !own.isMiniaturized && fits(own)
        }
    }

    /// 이 윈도우와 함께 묶인 탭들. 보이는 차례다.
    static func all(with window: NSWindow) -> [NSWindow] { window.tabGroup.map(\.windows).flatMap { $0.isEmpty ? nil : $0 } ?? [window] }

    /// 함께 묶인 문서의 탭들. 사람에게 탭의 수를 말하거나 탭이 몇인지로 가를 때는 이것을 센다.
    static func documents(with window: NSWindow) -> [NSWindow] { all(with: window).filter { $0.windowController?.document != nil } }

    /// 문서의 탭만 세어 `index`번째 앞이 묶음 전체에서는 몇째인가. 탭의 목록에는 문서만 보인다.
    static func place(amongDocuments index: Int, with window: NSWindow) -> Int {
        let (group, own) = (all(with: window), documents(with: window))
        return own.indices.contains(index) ? group.firstIndex(of: own[index]) ?? group.count : group.count
    }

    /// 묶음마다 하나씩, 앞에 보이는 탭. 화면이 옮겨 가기를 기다리는 문서는 아직 보인 적이 없다.
    ///
    /// 앞에 보이는 문서를 연 차례다. 문서가 아닌 탭이 앞이면 그 묶음에서 가장 먼저 연 문서의 차례이고, 문서가 없는 묶음은 뒤에 온다.
    static func shown() -> [NSWindow] {
        let opened = windows()
        let own = members().filter { isShown($0) && !awaits($0) }.map { one in (one, opened.firstIndex(of: one) ?? documents(with: one).compactMap(opened.firstIndex).min() ?? opened.count) }
        return own.sorted { $0.1 < $1.1 }.map(\.0)
    }

    /// 묶음에서 고른 탭인가. 혼자 있으면 참이다.
    static func isShown(_ window: NSWindow) -> Bool { all(with: window).count < 2 || window.tabGroup?.selectedWindow === window }

    /// 자리를 바꾸는 중이다. 그사이 고른 탭이 잠깐씩 달라진다.
    private(set) static var isMoving = false

    // MARK: 열기

    /// 사람이 연 문서를 처음 보이기 전에, 쓰던 문서 윈도우에서 지금 탭의 바로 뒤에 두고 `show`를 부른다. macOS가 되살린 것과 이미 자리를 정한 것은 여기로 오지 않는다.
    ///
    /// 받을 윈도우가 다른 데스크탑에 있으면 화면을 먼저 그리로 옮기고, `show`는 옮겨 간 뒤에 부른다. 넣고 고르기부터 하면 macOS가 묶음을 통째로 지금 데스크탑으로 끌어온다.
    static func place(_ window: NSWindow, then show: @escaping (NSWindow) -> Void) {
        arrivals.append((window, show))
        if arrivals.count == 1 { settleArrivals(isLate: false) }
    }

    /// 보일 차례를 기다리는 문서인가. 곧 보인다.
    static func awaits(_ window: NSWindow) -> Bool { arrivals.contains { $0.window === window } }

    /// 보일 차례를 기다리는 새 문서들. 온 차례대로다.
    private static var arrivals: [(window: NSWindow, show: (NSWindow) -> Void)] = []
    /// 화면이 옮겨 가는 동안 새 문서를 받기로 한 윈도우
    private static weak var awaited: NSWindow?
    private static var watch: (space: NSObjectProtocol, clock: Timer)?

    /// 화면을 이 윈도우가 있는 데스크탑으로 옮긴다. macOS에 데스크탑을 고르는 길은 없고, 윈도우를 앞으로 꺼내면 따라간다.
    static var travel: (NSWindow) -> Void = {
        NSApplication.shared.activate()
        $0.makeKeyAndOrderFront(nil)
    }
    /// 이만큼 지나도 옮겨 가지 않으면 그냥 넣는다. 시스템 설정에서 데스크탑을 따라가지 않게 해 두었으면 가지 않는다. 그러면 윈도우가 지금 데스크탑으로 와서, 적어도 문서는 눈앞에 열린다.
    static var patience: TimeInterval = 1

    private static func settleArrivals(isLate: Bool) {
        var host = awaited.flatMap { members().contains($0) && !standing($0).isMiniaturized ? $0 : nil }
        if host == nil {
            host = receiver.flatMap { all(with: $0).first(where: isShown) }.flatMap { members().contains($0) ? $0 : nil }
            // 받기로 한 것이 그사이 닫혔으면, 새로 고른 것에게도 옮겨 갈 시간을 준다.
            if let host, !standing(host).isHere { return wait(for: host) }
        } else if let host, !standing(host).isHere, !isLate { return }
        stopWaiting()
        // 보이는 동안 다른 문서가 또 열릴 수 있다.
        while let next = arrivals.first {
            // 기다리는 동안 닫은 문서는 보이지 않는다.
            if windows().contains(next.window) {
                // 기다리는 동안 업데이트 뒤의 되살리기가 다른 탭을 붙였으면 제 묶음이 있다. 혼자 옮기면 그 묶음이 갈라진다.
                if let host, all(with: next.window).count < 2, let shown = all(with: host).first(where: isShown), shown !== next.window { insert(next.window, after: shown) }
                next.show(next.window)
                host = next.window
            }
            arrivals.removeFirst()
        }
    }

    private static func wait(for host: NSWindow) {
        stopWaiting()
        awaited = host
        let space = NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.activeSpaceDidChangeNotification, object: nil, queue: .main) { _ in MainActor.assumeIsolated { settleArrivals(isLate: false) } }
        // 큰 파일을 이어 읽느라 앱이 멈춘 동안은 기다린 것이 아니다. 그래서 끝나는 때가 아니라 지나간 걸음을 센다. 걸음마다 보므로, 받을 윈도우가 닫혀 알림이 오지 않아도 이어진다.
        var left = 10
        let clock = Timer(timeInterval: patience / 10, repeats: true) { _ in MainActor.assumeIsolated { left -= 1; settleArrivals(isLate: left <= 0) } }
        RunLoop.main.add(clock, forMode: .common)
        watch = (space, clock)
        travel(host)
    }

    private static func stopWaiting() {
        watch.map { NSWorkspace.shared.notificationCenter.removeObserver($0.space) }
        watch?.clock.invalidate()
        (watch, awaited) = (nil, nil)
    }

    /// 화면이 옮겨 가는 동안 받을 윈도우로 온 글쇠인가. 그 윈도우가 먼저 키 윈도우가 되지만, 사람은 방금 연 문서에 치고 있다. 그대로 받으면 ⌘N 뒤에 바로 친 글이 옛 문서에 섞이고 거기 고른 글이 지워진다.
    ///
    /// 받지 않고 버린다. 맡아 두었다가 새 문서에 다시 보내면 어느 문서의 것인지, 입력기의 조합, 대화상자, 되풀이되는 글쇠를 모두 따로 다뤄야 한다. 길어야 1초이고, 새 문서가 보인 뒤에 치면 된다.
    static func ignores(_ event: NSEvent, for window: NSWindow) -> Bool { event.type == .keyDown && window === awaited && arrivals.contains { windows().contains($0.window) } }

    /// `host`의 바로 뒤에 넣는다. 창틀의 모습과 크기는 받는 쪽을 따른다. 고르지는 않는다.
    static func insert(_ window: NSWindow, after host: NSWindow) {
        let group = all(with: host)
        guard window !== host, let at = group.firstIndex(of: host) else { return }
        let old = group.firstIndex(of: window)
        insert(window, at: old.map { $0 <= at } == true ? at : at + 1, with: host)
    }

    /// `host`의 묶음에서 `index`번째가 되게 넣거나 옮긴다. 고른 탭은 그대로다.
    static func insert(_ window: NSWindow, at index: Int, with host: NSWindow) {
        let before = all(with: window)
        let selected = all(with: host).first(where: isShown) ?? host
        // 제 묶음 안에서 옮기는 것이면 남는 탭을 붙든다. 저를 먼저 빼므로 저는 붙들 것이 되지 못한다.
        guard let host = host === window ? before.first(where: { $0 !== window }) : host else { return }
        if !before.contains(host) {
            let own = window.member
            // 뒤의 탭으로 가면 화면에서 사라진다. 치던 글자를 먼저 넣는다.
            own?.leave()
            host.member.map { own?.wear($0.options) }
            // 처음 보일 때 다른 창에서 조금 비켜 놓는 것이 묶음을 통째로 옮기지 않게 한다.
            own?.shouldCascadeWindows = false
        }
        // 옮기는 사이의 모습은 사람에게 보이는 것이 아니다.
        isMoving = true
        // 묶인 채 다른 자리나 다른 묶음에 넣으면 macOS가 이따금 예외를 던진다. 먼저 뺀다.
        if before.count > 1 { window.tabGroup?.removeWindow(window) }
        if all(with: host).count < 2 { host.addTabbedWindow(window, ordered: index == 0 ? .below : .above) } else { host.tabGroup?.insertWindow(window, at: index) }
        // macOS는 고른 탭을 번호로 기억해, 앞에 하나가 들어오면 옆의 문서가 골라진다.
        host.tabGroup?.selectedWindow = selected
        isMoving = false
        // 아직 보인 적이 없는 탭은 윈도우 메뉴에 저절로 들지 않는다.
        NSApplication.shared.addWindowsItem(window, title: window.title, filename: false)
        settle(before + all(with: host))
    }

    /// `old`가 있던 자리와 크기를 `new`가 이어받고, `old`는 화면에서 빠진다. 앞에 보이던 것이면 `new`가 보인다.
    static func replace(_ old: NSWindow, with new: NSWindow) {
        // 아직 묶기 전이면, 적어 둔 자리도 이어받는다. 그대로 두면 닫힌 윈도우가 묶인다.
        for at in arrivals.indices where arrivals[at].window === old { arrivals[at].window = new }
        if awaited === old { awaited = new }
        for (group, all) in remembered { remembered[group] = all.map { $0.window === old ? ($0.at, new, $0.isShown) : $0 } }
        let (group, wasShown) = (all(with: old), isShown(old))
        if let own = new.member, let other = old.member {
            own.wear(other.options)
            (own.shouldCascadeWindows, own.isPlaced) = (false, true)
        }
        guard let at = group.firstIndex(of: old), group.count > 1 else {
            let wasVisible = old.isVisible
            if !old.styleMask.contains(.fullScreen) { new.setFrame(old.frame, display: false) }
            old.orderOut(nil)
            if wasVisible { new.windowController?.showWindow(nil) }
            return
        }
        insert(new, at: at, with: old)
        if wasShown { select(new) }
        old.orderOut(nil)
        settle(group + [new])
    }

    // MARK: 되살리기

    private static var remembered: [String: [(at: Int, window: NSWindow, isShown: Bool)]] = [:]

    /// 되살린 윈도우가 있던 자리. 모두 되살린 뒤에 묶는다.
    static func remember(_ window: NSWindow, in group: String, at index: Int, isShown: Bool) { remembered[group, default: []].append((index, window, isShown)) }

    static func rejoin() {
        let all = remembered.values.map { group in group.sorted { $0.at < $1.at } }
        remembered = [:]
        let before = front
        for own in all {
            // 파일을 열며 켰으면 그 문서가 되살린 것의 옆 탭으로 먼저 와 있다. 옆에 그대로 두고, 보고 있으면 밀어내지 않는다.
            let guests = own.flatMap { one in self.all(with: one.window).filter { guest in !own.contains { $0.window === guest } }.map { (window: $0, after: one.window, isShown: isShown($0)) } }
            for (last, next) in zip(own, own.dropFirst()) { insert(next.window, after: last.window) }
            // 거꾸로 넣어야 한 문서의 옆에 온 여럿이 온 차례대로 선다.
            for guest in guests.reversed() { insert(guest.window, after: guest.after) }
            if let shown = guests.first(where: \.isShown)?.window ?? own.first(where: \.isShown)?.window ?? own.first?.window { select(shown) }
        }
        // 맨 앞에 있던 문서나, 그것이 든 묶음이 그대로 맨 앞이다.
        // 파일을 열며 켜서 화면이 다른 데스크탑으로 가는 중이면 붙잡지 않는다.
        if !all.isEmpty, arrivals.isEmpty, let before { self.all(with: before).first(where: isShown)?.makeKeyAndOrderFront(nil) }
    }

    // MARK: 옮기기

    /// 묶음에서 이 문서로 가고, 그 윈도우를 앞으로 꺼낸다.
    static func bring(_ window: NSWindow) {
        select(window)
        window.makeKeyAndOrderFront(nil)
    }

    /// 이 문서로 간다. 치던 글자는 떠나기 전에 넣는다.
    static func select(_ window: NSWindow) {
        guard let group = window.tabGroup, all(with: window).count > 1, group.selectedWindow !== window else { return }
        let old = group.selectedWindow?.member
        old?.leave()
        // 모양 창에 치고 있었으면 키는 그 창이다. 탭을 바꾼 뒤에 감추면 macOS가 주인인 옛 탭을 앞으로 꺼내, 두 문서가 겹쳐 보인다.
        let key = NSApplication.shared.keyWindow
        let isKey = key.map { $0 === group.selectedWindow || $0.parent === group.selectedWindow } ?? false
        old?.followPanels(isShown: false)
        if let old { window.member?.comeForward(from: old) }
        group.selectedWindow = window
        if isKey { window.makeKeyAndOrderFront(nil) }
        settle(group.windows)
    }

    /// 옆의 탭으로 간다. 끝에서는 처음으로 돈다. 문서에서는 문서끼리 돈다.
    static func step(from window: NSWindow, by way: Int) {
        let own = documents(with: window)
        let group = own.contains(window) ? own : all(with: window)
        guard let at = group.firstIndex(of: window), group.count > 1 else { return }
        select(group[(at + way + group.count) % group.count])
    }

    /// 새 윈도우로 뗀다. `corner`는 왼쪽 위의 자리이고, 주지 않으면 떠난 윈도우에서 조금 비켜 놓는다. `point`는 놓은 자리로, 그것이 있는 화면의 안에 들어오게 한다. 시트가 떠 있는 문서는 떼지 않는다.
    @discardableResult
    static func detach(_ window: NSWindow, to corner: NSPoint? = nil, near point: NSPoint? = nil) -> Bool {
        guard let group = window.tabGroup, all(with: window).count > 1, window.attachedSheet == nil else { return false }
        // 뒤의 탭은 떼기 전까지 옛 자리에 있을 수 있다. 자리와 화면은 보이던 윈도우의 것이다.
        let shown = group.selectedWindow ?? window
        var (left, frame, screen) = (group.windows, shown.frame, shown.screen)
        // 전체 화면의 크기는 윈도우의 크기가 아니다.
        if shown.styleMask.contains(.fullScreen), let own = window.member { frame.size = own.usualSize(on: shown.screen) }
        window.member?.leave()
        group.removeWindow(window)
        let corner = corner ?? NSPoint(x: frame.minX + 28, y: frame.maxY - 28)
        let wanted = CGRect(origin: NSPoint(x: corner.x, y: corner.y - frame.height), size: frame.size)
        if let point, let own = NSScreen.screens.first(where: { NSMouseInRect(point, $0.frame, false) }) { screen = own }
        window.setFrame((screen ?? NSScreen.main).map { held(wanted, in: $0.visibleFrame) } ?? wanted, display: true)
        settle(left)
        window.member?.followedSize = window.frame.size
        window.makeKeyAndOrderFront(nil)
        return true
    }

    /// 화면 안에 넣는다. 화면보다 크면 줄인다.
    static func held(_ own: CGRect, in screen: CGRect) -> CGRect {
        let size = CGSize(width: min(own.width, screen.width), height: min(own.height, screen.height))
        return CGRect(origin: CGPoint(x: max(screen.minX, min(own.minX, screen.maxX - size.width)), y: max(screen.minY, min(own.maxY - size.height, screen.maxY - size.height))), size: size)
    }

    /// 다른 윈도우를 모두 이 윈도우의 탭으로 모은다. 시트가 떠 있거나 줄여 둔 것은 그대로 둔다.
    static func merge(into host: NSWindow) {
        // 묶음마다 사람이 정한 차례를 지킨다. 연 차례로 옮기면 섞인다.
        for group in shown().map(all) where !group.contains(host) && !group.contains(where: \.isMiniaturized) {
            for window in group where window.attachedSheet == nil { all(with: host).last.map { insert(window, after: $0) } }
        }
    }

    /// 묶음이 바뀌었다. 저마다 제 자리를 다시 본다.
    static func settle(_ windows: [NSWindow]) { for own in windows { own.member?.followTabs() } }
}
