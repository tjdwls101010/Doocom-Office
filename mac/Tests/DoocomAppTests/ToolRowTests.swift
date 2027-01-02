import AppKit
import DesignSystem
import DoocomKit
import Testing
@testable import DoocomApp

/// 리본의 탭 줄 양 끝의 도구
@MainActor
struct ToolRowTests {
    private func row(_ own: Bench) -> ToolRow { own.window.workspace.tools }
    private func shown(_ own: Bench) -> [NSButton] { row(own).subviews.compactMap { $0 as? NSButton }.filter { !$0.isHidden }.sorted { $0.frame.minX < $1.frame.minX } }
    private func names(_ own: Bench) -> [String] { shown(own).map { $0.accessibilityLabel() ?? $0.title } }
    /// 리본의 탭이 있는 자리. 화면을 읽어 주는 기능이 받는 것과 같다.
    private func tabs(_ own: Bench) -> [CGRect] {
        let ribbon = own.window.workspace.ribbon
        return (ribbon.accessibilityChildren() ?? []).compactMap { $0 as? NSAccessibilityElement }.map { $0.accessibilityFrameInParentSpace() }
    }
    private func open(_ layout: ChromeLayout, width: CGFloat, assist: Bool = true) throws -> Bench {
        let own = Bench(try Report.make(), view: { var own = ViewOptions(); own.layout = layout; return own }())
        own.window.preferences.assistIsOn = assist
        own.resize(CGSize(width: width, height: 700))
        return own
    }

    @Test("폭과 구성이 어떻든 단추가 겹치지 않고 모두 보이며 눌린다. 좁아지면 공유, 검색의 글, 넣기의 이름, 탭의 여백 차례로 줄인다", arguments: [ChromeLayout.ribbon, .compact], [640, 760, 1160, 1600] as [CGFloat])
    func fitting(_ layout: ChromeLayout, _ width: CGFloat) throws {
        let own = try open(layout, width: width)
        if layout == .ribbon {
            // 탭이 가장 많을 때다.
            try own.pick(.object(Report.box))
            own.settle()
            #expect(tabs(own).count == 9)
        }
        let (buttons, row) = (shown(own), row(own))
        for (one, next) in zip(buttons, buttons.dropFirst()) { #expect(one.frame.maxX <= next.frame.minX, "\(width): \(names(own))") }
        #expect(buttons.first!.frame.minX >= 0 && buttons.last!.frame.maxX <= width)
        for id in ["view.sidebar", "edit.undo", "edit.redo", "view.inspector", "view.assist"] as [CommandID] { #expect(row.button(id) != nil, "\(id) \(width)") }
        // 탭은 도구 사이에 있고, 벌어지지도 겹치지도 않는다.
        if layout == .ribbon {
            let all = tabs(own)
            let (left, right) = (row.button("edit.redo")!.frame.maxX, buttons.first { $0.frame.minX > row.button("edit.redo")!.frame.maxX }!.frame.minX)
            #expect(all.count >= 8 && all.first!.minX >= left && all.first!.minX - left < 24 && all.last!.maxX <= right, "\(width): \(all.map(\.debugDescription))")
        }
        // 눌리는 것은 그 단추다. 탭을 누르면 리본이 받는다.
        let frame = own.frame
        for button in buttons { #expect(frame.hitTest(frame.convert(CGPoint(x: button.bounds.midX, y: button.bounds.midY), from: button)) === button, "\(width): \(button.title)") }
        if layout == .ribbon, let first = tabs(own).first { #expect(frame.hitTest(frame.convert(CGPoint(x: first.midX, y: ToolRow.height / 2), from: own.window.workspace.ribbon)) === own.window.workspace.ribbon) }
    }

    @Test("줄이는 차례")
    func order() throws {
        for layout in [ChromeLayout.ribbon, .compact] {
            let own = try open(layout, width: 1600)
            var seen: [[String]] = []
            func look() -> [String] {
                var out: [String] = []
                if row(own).button("file.share") == nil { out.append("공유") }
                if !shown(own).contains(where: { $0 is PaletteButton }) { out.append("검색의 글") }
                if layout == .compact, !shown(own).contains(where: { $0.frame.width > 30 && !($0 is PaletteButton) }) { out.append("넣기의 이름") }
                if layout == .ribbon, row(own).tabs.padding < 24 { out.append("탭의 여백") }
                return out
            }
            for width in stride(from: CGFloat(1600), through: 400, by: -10) {
                own.window.workspace.setFrameSize(CGSize(width: width, height: 700))
                own.window.workspace.layoutSubtreeIfNeeded()
                if seen.last != look() { seen.append(look()) }
            }
            let wanted = layout == .ribbon ? [[], ["공유"], ["공유", "검색의 글"], ["공유", "검색의 글", "탭의 여백"]] : [[], ["공유"], ["공유", "검색의 글"], ["공유", "검색의 글", "넣기의 이름"]]
            #expect(seen == wanted, "\(layout): \(seen)")
        }
    }

    @Test("두 윗줄은 40과 34이고, 리본은 탭 줄의 바로 아래다. 리본을 접거나 간결 구성이면 본문이 그만큼 올라온다")
    func heights() throws {
        let own = try open(.ribbon, width: 1240)
        let view = own.window.workspace
        #expect(view.safeAreaInsets.top == 40, "\(view.safeAreaInsets.top)")
        func top(_ one: NSView) -> CGFloat { view.convert(one.bounds, from: one).minY }
        #expect(top(view.tools) == 40 && view.tools.frame.height == 34 && top(view.ribbon) == 40)
        let open = top(view.sidebar)
        own.window.perform("view.ribbon.open")
        own.settle()
        #expect(top(view.sidebar) == 40 + 34 + 1 && open > top(view.sidebar))
        own.window.perform("view.ribbon.open")
        own.window.perform("view.compact")
        own.settle()
        #expect(top(view.sidebar) == 40 + 34 + 1 && view.ribbon.isHidden && !view.tools.isHidden)
    }

    @Test("공유할 곳을 고르는 창은 공유 단추에 붙고, 좁아서 단추가 없으면 같은 줄의 단추에 붙는다")
    func sharing() throws {
        let own = try open(.ribbon, width: 1600)
        #expect(own.window.shareAnchor.view === row(own).button("file.share") && own.window.shareAnchor.rect == row(own).button("file.share")!.bounds)
        own.resize(CGSize(width: 700, height: 700))
        #expect(row(own).button("file.share") == nil && own.window.shareAnchor.view === row(own).button("view.inspector"))
    }

    @Test("두컴 AI의 단추는 켠 사람에게만 있고, 보지 않은 답이 있으면 점이 찍힌다. 한 윈도우를 좁혀도 다른 윈도우의 단추는 그대로다")
    func windows() throws {
        let (one, two) = (try open(.ribbon, width: 1600, assist: false), try open(.ribbon, width: 1600))
        #expect(row(one).button("view.assist") == nil && row(two).button("view.assist") != nil)
        one.resize(CGSize(width: 700, height: 700))
        #expect(row(one).button("file.share") == nil && row(two).button("file.share") != nil)
        var state = two.window.state
        #expect((row(two).button("view.assist") as? ToolButton)?.hasNews == false)
        state.assist.hasNews = true
        row(two).update(state)
        #expect((row(two).button("view.assist") as? ToolButton)?.hasNews == true)
        // 다음에 상태가 바뀌어도 화면을 읽어 주는 기능이 새 답이 있다는 것을 안다.
        row(two).update(state)
        #expect(row(two).button("view.assist")?.accessibilityHelp() == "새 답이 있음")
    }

    @Test("배포용, 읽기 전용, 암호는 상태줄에 늘 보인다. 좁으면 짧은 말이 되고 온 말은 도움말에 있으며, 알림의 자리를 빼앗지 않는다")
    func bound() throws {
        #expect(Bound(isEditable: true, isFileLocked: false, lock: .none) == nil)
        #expect(Bound(isEditable: false, isFileLocked: true, lock: .none)?.short == "배포용")
        let both = try #require(Bound(isEditable: true, isFileLocked: true, lock: .locked))
        // 저장하면 풀릴 문서를 암호 문서라고 하지 않는다.
        #expect(Bound(isEditable: true, isFileLocked: false, lock: .willUnlock)?.short == "암호 해제" && Bound(isEditable: true, isFileLocked: false, lock: .willLock)?.short == "암호 설정")
        #expect(both.told == "읽기 전용 파일 · 암호 문서" && both.short == "읽기 전용 · 암호")
        let own = Bench(try EngineSession(opening: fixture("distributed.hwp")))
        let status = own.window.workspace.status
        func words() -> [String] { (status.accessibilityValue() as? String)?.components(separatedBy: ", ") ?? [] }
        for width in [1240, 640] as [CGFloat] {
            own.resize(CGSize(width: width, height: 700))
            #expect(words().contains("배포용 문서(읽기 전용)"), "\(width): \(words())")
            own.window.say("저장할 수 없습니다. 이 폴더에 쓸 권한이 없습니다. 다른 위치를 선택한 후 다시 시도하세요", isUrgent: true)
            #expect(status.messageRoom >= 160 && words().contains("배포용 문서(읽기 전용)"), "\(width): \(status.messageRoom)")
            try Screen.shoot(status, "상태줄-배포용-\(Int(width))")
            own.window.say(nil)
        }
    }

    @Test("읽기 전용 문서에서도 고른 글자 수는 긴 알림에 밀려나지 않는다")
    func counting() throws {
        let own = Bench(try EngineSession(opening: fixture("distributed.hwp")))
        own.resize(CGSize(width: 900, height: 700))
        own.session.selectAll()
        own.page.refresh()
        own.settle()
        let status = own.window.workspace.status
        own.window.say("“2026년 사업 추진 계획(최종).pdf”로 내보냈습니다. 이 파일에는 암호가 걸리지 않습니다. 다른 사람에게 보내기 전에 확인하세요")
        #expect((status.accessibilityValue() as? String)?.contains("자 선택") == true, "\(status.accessibilityValue() ?? "")")
    }

    @Test("키보드 탐색을 켜면 영역을 도는 글쇠가 도구 줄에도 가고, Tab이 그 안을 돈다")
    func keys() throws {
        let old = KeyboardNavigation.isOn
        defer { KeyboardNavigation.isOn = old }
        let own = try open(.ribbon, width: 1240)
        for (isOn, reaches) in [(false, false), (true, true)] {
            KeyboardNavigation.isOn = { isOn }
            own.window.window?.makeFirstResponder(own.page)
            var seen = false
            for _ in 0..<5 {
                _ = own.window.workspace.moveFocus(1)
                if FocusOrder.holds(row(own), in: own.window.window) { seen = true; break }
            }
            #expect(seen == reaches)
        }
        let first = try #require(own.window.window?.firstResponder as? NSView)
        #expect(first === row(own).button("view.sidebar") && first.nextValidKeyView !== first && first.nextValidKeyView?.isDescendant(of: row(own)) == true)
    }

    @Test("화면을 읽어 주는 차례는 도구가 먼저고 리본이 다음이다. ⎋는 본문으로 돌아가고, 빈 도구 막대는 메뉴에서 가릴 수 없다")
    func reading() throws {
        let own = try open(.ribbon, width: 1240)
        let view = own.window.workspace
        #expect(view.ribbon.superview?.accessibilityChildren()?.compactMap { ($0 as? NSView)?.accessibilityLabel() } == ["도구 막대", "리본"])
        let window = try #require(own.window.window)
        #expect(!window.validateMenuItem(NSMenuItem(title: "", action: #selector(NSWindow.toggleToolbarShown(_:)), keyEquivalent: "")))
        window.makeFirstResponder(view.sidebar)
        view.tools.cancelOperation(nil)
        #expect(window.firstResponder === own.page)
    }

    @Test("단축키를 바꾸면 도구의 도움말과 검색 칸의 글쇠가 바로 따라온다")
    func shortcuts() throws {
        let own = try open(.ribbon, width: 1600)
        let search = try #require(shown(own).first { $0 is PaletteButton } as? PaletteButton)
        #expect(search.keys == "⌘K" && search.toolTip == "모든 기능 검색  ⌘K")
        own.window.preferences.shortcuts = ["view.sidebar": ["⌃⌥S"], "view.palette": ["⌃⌥K"]]
        #expect(row(own).button("view.sidebar")?.toolTip?.contains("⌃⌥S") == true && search.keys == "⌃⌥K", "\(row(own).button("view.sidebar")?.toolTip ?? "") \(search.keys)")
    }
}
