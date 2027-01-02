import AppKit
import DoocomKit

/// 앱을 다시 켰을 때 창마다 보던 자리로 돌아간다. 창과 문서를 되살리는 것은 시스템이고, 되살릴지도 시스템 설정이 정한다. 여기서는 무엇을 보고 있었는지만 맡긴다.
extension DocumentWindowController {
    private enum Key {
        static let (caret, page, x, y) = ("doocom.caret", "doocom.page", "doocom.x", "doocom.y")
        static let (zoom, fit, spread, paged, pane) = ("doocom.zoom", "doocom.fit", "doocom.spread", "doocom.paged", "doocom.pane")
        /// 0.4까지는 폭 맞춤만 적었다.
        static let fitsWidth = "doocom.fitsWidth"
        /// 어느 묶음의 몇째 탭이고 앞에 보였는가
        static let (tabs, tab, shown) = ("doocom.tabs", "doocom.tab", "doocom.shown")
        static let (layout, sidebar, inspector) = ("doocom.layout", "doocom.sidebar", "doocom.inspector")
    }

    override func encodeRestorableState(with coder: NSCoder) {
        super.encodeRestorableState(with: coder)
        if let window, let group = window.tabGroup, case let all = Tabs.all(with: window), all.count > 1 {
            coder.encode("\(ObjectIdentifier(group))", forKey: Key.tabs)
            coder.encode(all.firstIndex(of: window) ?? 0, forKey: Key.tab)
            coder.encode(Tabs.isShown(window), forKey: Key.shown)
        }
        // 되살림의 기록은 암호 없이 디스크에 남는다. 암호 문서는 어디를 보고 있었는지도 적지 않는다.
        guard session.state?.lock == EngineState.Lock.none else { return }
        // 모든 쪽 보기에 있었으면 거기 들어가기 전에 보던 자리다.
        let shown = reading ?? pageView.pagePoint(pageView.visibleRect.origin)
        coder.encode(session.place?.caret, forKey: Key.caret)
        coder.encode(shown.page, forKey: Key.page)
        coder.encode(Double(shown.point.x), forKey: Key.x)
        coder.encode(Double(shown.point.y), forKey: Key.y)
        coder.encode(Double(pageView.zoom), forKey: Key.zoom)
        coder.encode(pageView.fit.rawValue, forKey: Key.fit)
        coder.encode(options.spread, forKey: Key.spread)
        coder.encode(options.paged, forKey: Key.paged)
        coder.encode(workspace.sidebar.pane.rawValue, forKey: Key.pane)
        coder.encode(options.layout.rawValue, forKey: Key.layout)
        coder.encode(options.sidebar, forKey: Key.sidebar)
        coder.encode(options.inspector, forKey: Key.inspector)
    }

    override func restoreState(with coder: NSCoder) {
        super.restoreState(with: coder)
        isPlaced = true
        if let window, let tabs = coder.decodeObject(of: NSString.self, forKey: Key.tabs) as String? { Tabs.remember(window, in: tabs, at: coder.decodeInteger(forKey: Key.tab), isShown: coder.decodeBool(forKey: Key.shown)) }
        guard coder.containsValue(forKey: Key.zoom) else { return }
        if let own = coder.decodeObject(of: NSString.self, forKey: Key.layout).flatMap({ ChromeLayout(rawValue: $0 as String) }) {
            restoreOptions {
                $0.layout = own
                ($0.spread, $0.paged) = (coder.decodeBool(forKey: Key.spread), coder.decodeBool(forKey: Key.paged))
                ($0.sidebar, $0.inspector) = (coder.decodeBool(forKey: Key.sidebar), coder.decodeBool(forKey: Key.inspector))
            }
        }
        SidebarView.Pane(rawValue: coder.decodeInteger(forKey: Key.pane)).map(workspace.sidebar.select)
        workspace.layoutSubtreeIfNeeded()
        // 그사이 문서가 짧아졌으면 그 자리가 없을 수 있다. 그러면 처음에 둔다.
        if let caret = coder.decodeObject(of: NSString.self, forKey: Key.caret) as String? { try? session.select(from: caret, to: caret) }
        let fit = coder.decodeObject(of: NSString.self, forKey: Key.fit).flatMap { PageView.Fit(rawValue: $0 as String) } ?? (coder.decodeBool(forKey: Key.fitsWidth) ? .width : .none)
        if fit == .none { pageView.setZoom(coder.decodeDouble(forKey: Key.zoom)) } else { pageView.fit(fit) }
        let page = coder.decodeInteger(forKey: Key.page)
        let point = CGPoint(x: coder.decodeDouble(forKey: Key.x), y: coder.decodeDouble(forKey: Key.y))
        if pageView.pageFrames.indices.contains(page) { pageView.look(at: (page, point)) }
        pageView.refresh(scrollToCaret: false)
    }

    // MARK: 창의 크기

    /// 마지막으로 쓰던 창의 크기에서, 이 화면에 들어가는 만큼만
    static func size(_ usual: CGSize?, on screen: NSScreen?) -> CGSize {
        let own = usual ?? CGSize(width: 1240, height: 900)
        guard let room = screen?.visibleFrame.size else { return own }
        return CGSize(width: min(own.width, room.width), height: min(own.height, room.height))
    }

    func usualSize(on screen: NSScreen?) -> CGSize { Self.size(preferences.windowSize, on: screen) }

    /// 크기를 다 바꾼 뒤에 한 번만 적는다. 전체 화면은 창의 크기가 아니다.
    @objc func resized() {
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(keepSize), object: nil)
        perform(#selector(keepSize), with: nil, afterDelay: 0.3, inModes: [.common])
    }

    @objc func keepSize() {
        guard let window, !window.styleMask.contains(.fullScreen), window.isVisible else { return }
        // 탭이 되거나 앞으로 나오거나 떼어지며 묶음의 크기를 따른 것은 사람이 바꾼 것이 아니다.
        guard window.frame.size != followedSize else { return }
        followedSize = nil
        preferences.windowSize = window.frame.size
    }
}
