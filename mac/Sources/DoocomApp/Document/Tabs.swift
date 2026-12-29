import AppKit

/// 문서 윈도우를 탭으로 묶고 푸는 일. 묶음과 차례와 고른 탭은 macOS의 탭 묶음이 쥐고, 문서마다 윈도우와 컨트롤러가 하나인 것은 그대로다.
///
/// 뒤의 탭도 `isVisible`이 참일 수 있다. 앞에 보이는 문서인지는 `isShown`으로 묻는다.
@MainActor
enum Tabs {
    /// 열린 문서 윈도우들. 시험은 이것과 `front`를 바꾼다.
    static var windows: () -> [NSWindow] = { NSDocumentController.shared.documents.flatMap(\.windowControllers).compactMap { $0 is DocumentWindowController ? $0.window : nil } }

    /// 맨 앞의 문서 윈도우. 줄여 둔 것과 다른 앱의 전체 화면 뒤에 있는 것은 아니다.
    static var front: () -> NSWindow? = {
        let app = NSApplication.shared
        return ([app.mainWindow].compactMap { $0 } + app.orderedWindows).first { $0 is DocumentWindow && $0.isVisible && !$0.isMiniaturized && $0.isOnActiveSpace }
    }

    /// 이 윈도우와 함께 묶인 탭들. 보이는 차례다.
    static func all(with window: NSWindow) -> [NSWindow] { window.tabGroup.map(\.windows).flatMap { $0.isEmpty ? nil : $0 } ?? [window] }

    /// 묶음마다 하나씩, 앞에 보이는 탭
    static func shown() -> [NSWindow] { windows().filter(isShown) }

    /// 묶음에서 고른 탭인가. 혼자 있으면 참이다.
    static func isShown(_ window: NSWindow) -> Bool { all(with: window).count < 2 || window.tabGroup?.selectedWindow === window }

    /// 자리를 바꾸는 중이다. 그사이 고른 탭이 잠깐씩 달라진다.
    private(set) static var isMoving = false

    // MARK: 열기

    /// 사람이 연 문서를 처음 보이기 전에, 맨 앞의 문서 윈도우에서 지금 탭의 바로 뒤에 둔다. macOS가 되살린 것과 이미 자리를 정한 것은 그대로다.
    static func place(_ window: NSWindow) {
        guard let front = front().flatMap({ all(with: $0).first(where: isShown) }), front !== window else { return }
        insert(window, after: front)
    }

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
            let (own, other) = (window.windowController as? DocumentWindowController, host.windowController as? DocumentWindowController)
            // 뒤의 탭으로 가면 화면에서 사라진다. 치던 글자를 먼저 넣는다.
            own?.leave()
            other.map { own?.wear($0.options) }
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
        for (group, all) in remembered { remembered[group] = all.map { $0.window === old ? ($0.at, new, $0.isShown) : $0 } }
        let (group, wasShown) = (all(with: old), isShown(old))
        if let own = new.windowController as? DocumentWindowController, let other = old.windowController as? DocumentWindowController {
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
        let before = front()
        for own in all {
            // 파일을 열며 켰으면 그 문서가 되살린 것의 옆 탭으로 먼저 와 있다. 옆에 그대로 두고, 보고 있으면 밀어내지 않는다.
            let guests = own.flatMap { one in self.all(with: one.window).filter { guest in !own.contains { $0.window === guest } }.map { (window: $0, after: one.window, isShown: isShown($0)) } }
            for (last, next) in zip(own, own.dropFirst()) { insert(next.window, after: last.window) }
            // 거꾸로 넣어야 한 문서의 옆에 온 여럿이 온 차례대로 선다.
            for guest in guests.reversed() { insert(guest.window, after: guest.after) }
            if let shown = guests.first(where: \.isShown)?.window ?? own.first(where: \.isShown)?.window ?? own.first?.window { select(shown) }
        }
        // 맨 앞에 있던 문서나, 그것이 든 묶음이 그대로 맨 앞이다.
        if !all.isEmpty, let before { self.all(with: before).first(where: isShown)?.makeKeyAndOrderFront(nil) }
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
        (group.selectedWindow?.windowController as? DocumentWindowController)?.leave()
        // 모양 창에 치고 있었으면 키는 그 창이다. 탭을 바꾼 뒤에 감추면 macOS가 주인인 옛 탭을 앞으로 꺼내, 두 문서가 겹쳐 보인다.
        let key = NSApplication.shared.keyWindow
        let isKey = key.map { $0 === group.selectedWindow || $0.parent === group.selectedWindow } ?? false
        (group.selectedWindow?.windowController as? DocumentWindowController)?.followPanels(isShown: false)
        if let own = window.windowController as? DocumentWindowController, let other = group.selectedWindow?.windowController as? DocumentWindowController { own.comeForward(from: other) }
        group.selectedWindow = window
        if isKey { window.makeKeyAndOrderFront(nil) }
        settle(group.windows)
    }

    /// 옆의 탭으로 간다. 끝에서는 처음으로 돈다.
    static func step(from window: NSWindow, by way: Int) {
        let group = all(with: window)
        guard let at = group.firstIndex(of: window), group.count > 1 else { return }
        select(group[(at + way + group.count) % group.count])
    }

    /// 새 윈도우로 뗀다. 자리를 주지 않으면 떠난 윈도우에서 조금 비켜 놓는다. `point`는 놓은 자리로, 그것이 있는 화면의 안에 들어오게 한다. 시트가 떠 있는 문서는 떼지 않는다.
    @discardableResult
    static func detach(_ window: NSWindow, to origin: NSPoint? = nil, near point: NSPoint? = nil) -> Bool {
        guard let group = window.tabGroup, all(with: window).count > 1, window.attachedSheet == nil else { return false }
        // 뒤의 탭은 떼기 전까지 옛 자리에 있을 수 있다. 자리와 화면은 보이던 윈도우의 것이다.
        let shown = group.selectedWindow ?? window
        var (left, frame, screen) = (group.windows, shown.frame, shown.screen)
        // 전체 화면의 크기는 윈도우의 크기가 아니다.
        if shown.styleMask.contains(.fullScreen), let own = window.windowController as? DocumentWindowController { frame.size = DocumentWindowController.size(own.preferences.windowSize, on: shown.screen) }
        (window.windowController as? DocumentWindowController)?.leave()
        group.removeWindow(window)
        let wanted = CGRect(origin: origin ?? NSPoint(x: frame.minX + 28, y: frame.minY - 28), size: frame.size)
        if let point, let own = NSScreen.screens.first(where: { NSMouseInRect(point, $0.frame, false) }) { screen = own }
        window.setFrame((screen ?? NSScreen.main).map { held(wanted, in: $0.visibleFrame) } ?? wanted, display: true)
        settle(left)
        (window.windowController as? DocumentWindowController)?.followedSize = window.frame.size
        window.makeKeyAndOrderFront(nil)
        return true
    }

    /// 화면 안에 넣는다. 화면보다 크면 줄인다.
    static func held(_ own: CGRect, in screen: CGRect) -> CGRect {
        let size = CGSize(width: min(own.width, screen.width), height: min(own.height, screen.height))
        return CGRect(origin: CGPoint(x: max(screen.minX, min(own.minX, screen.maxX - size.width)), y: max(screen.minY, min(own.maxY - size.height, screen.maxY - size.height))), size: size)
    }

    /// 다른 문서 윈도우를 모두 이 윈도우의 탭으로 모은다. 시트가 떠 있거나 줄여 둔 것은 그대로 둔다.
    static func merge(into host: NSWindow) {
        // 묶음마다 사람이 정한 차례를 지킨다. 연 차례로 옮기면 섞인다.
        for group in shown().map(all) where !group.contains(host) && !group.contains(where: \.isMiniaturized) {
            for window in group where window.attachedSheet == nil { all(with: host).last.map { insert(window, after: $0) } }
        }
    }

    // MARK: 닫기

    private static let asker = CloseAsker()

    /// 이 문서들을 닫는다. 저장할지 하나씩 묻고, 하나라도 취소하거나 저장하지 못하면 아무것도 닫지 않는다.
    static func close(_ windows: [NSWindow]) {
        let documents = windows.compactMap { $0.windowController?.document as? NSDocument }
        if !asker.isAsking { asker.documents = { documents.filter { !$0.windowControllers.isEmpty } } }
        asker.ask {
            let chosen = asker.documents()
            // 묻는 쪽은 앱과 함께 산다. 놓지 않으면 닫은 문서가 메모리에 남는다.
            asker.documents = { [] }
            if $0 { chosen.forEach { $0.close() } }
        }
    }

    /// 묶음이 바뀌었다. 저마다 제 자리를 다시 본다.
    static func settle(_ windows: [NSWindow]) { for own in windows { (own.windowController as? DocumentWindowController)?.followTabs() } }
}
