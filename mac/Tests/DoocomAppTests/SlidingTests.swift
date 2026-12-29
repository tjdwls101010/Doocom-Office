import AppKit
import Testing
@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 사이드바와 속성 패널을 켜고 끌 때의 움직임
@MainActor
@Suite(.serialized)
struct SlidingTests {
    private func open(sidebar: Bool = false, inspector: Bool = false, width: CGFloat = 1300) throws -> Bench {
        let bench = Bench(try Report.make(), view: ViewOptions(sidebar: sidebar, inspector: inspector))
        bench.resize(CGSize(width: width, height: 700))
        return bench
    }

    /// 시험의 창은 화면에 없어 보통은 움직이지 않는다. 이 안에서만 움직인다.
    private func moving(_ body: () throws -> Void) rethrows {
        let own = WorkspaceView.canMove
        defer { WorkspaceView.canMove = own }
        WorkspaceView.canMove = { _ in true }
        try body()
    }

    private func press(_ id: CommandID, _ bench: Bench) {
        bench.window.perform(id)
        bench.window.workspace.layoutSubtreeIfNeeded()
    }

    private func wait(_ bench: Bench) { let end = Date(timeIntervalSinceNow: 3); while bench.window.workspace.isSliding, Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) } }

    /// 움직임이 시작하고 끝나는 거리
    private func slide(_ view: NSView) throws -> (from: CGFloat, to: CGFloat) {
        let own = try #require(view.layer?.animation(forKey: "slide") as? CABasicAnimation)
        return (try #require(own.fromValue as? CGFloat), try #require(own.toValue as? CGFloat))
    }

    /// 첫 쪽의 왼쪽 끝이 창의 어디에 있는가. 옮겨 그리는 거리는 넣지 않는다.
    private func paper(_ bench: Bench) -> CGFloat { bench.window.workspace.convert(bench.page.pageFrames[0].origin, from: bench.page).x }

    @Test("판과 종이가 있던 곳에서 새 곳으로 이어져 움직이고, 끝나면 바로 놓은 것과 같은 자리다", arguments: ["view.sidebar", "view.inspector"] as [CommandID])
    func slides(id: CommandID) throws {
        for start in [false, true] {
            let isSidebar = id == "view.sidebar"
            let still = try open(sidebar: isSidebar && start, inspector: !isSidebar && start)
            let bench = try open(sidebar: isSidebar && start, inspector: !isSidebar && start)
            let (before, view) = (paper(bench), bench.window.workspace)
            let panel: NSView = isSidebar ? view.sidebar : view.inspector
            press(id, still)
            #expect(!still.window.workspace.isSliding, "창이 화면에 없으면 바로 바뀐다")
            try moving {
                press(id, bench)
                #expect(view.isSliding && !panel.isHidden)
                let (page, own) = (try slide(bench.page), try slide(panel))
                #expect(abs(paper(bench) + page.from - before) < 1, "종이는 보이던 곳에서 떠난다")
                #expect(abs(paper(bench) + page.to - paper(still)) < 1, "마지막에 놓일 곳까지 간다")
                #expect(abs(own.from) == (start ? 0 : panel.frame.width + 1) && abs(own.to) == (start ? panel.frame.width + 1 : 0))
                #expect((isSidebar ? own.from + own.to < 0 : own.from + own.to > 0), "창의 자기 쪽 끝으로 드나든다")
                #expect(try slide(view.ruler) == page)
                // 본문은 움직이는 판의 끝까지만 보인다. 판의 바탕이 비쳐도 그 뒤로 본문이 보이지 않는다.
                let mask = try #require(view.scroll.superview?.layer?.mask)
                let width = try #require(mask.animation(forKey: "bounds.size.width") as? CABasicAnimation)
                let grows = (width.toValue as? CGFloat ?? 0) - (width.fromValue as? CGFloat ?? 0)
                #expect(abs(grows) == panel.frame.width + 1 && (grows > 0) == start && mask.frame.width == width.toValue as? CGFloat)
                wait(bench)
            }
            let same = still.window.workspace
            #expect(view.scroll.superview?.layer?.mask == nil)
            #expect(!view.isSliding && panel.isHidden == start && bench.page.layer?.animation(forKey: "slide") == nil && panel.layer?.animation(forKey: "slide") == nil)
            #expect(view.scroll.frame == same.scroll.frame && view.ruler.frame == same.ruler.frame && bench.page.pageFrames == still.page.pageFrames && view.scroll.contentView.bounds == same.scroll.contentView.bounds)
        }
    }

    @Test("도중에 다시 누르면 그 자리에서 되돌아가고, 그동안 창의 크기가 바뀌면 바로 놓인다")
    func turnsBack() throws {
        let bench = try open()
        let view = bench.window.workspace
        let before = (paper(bench), view.scroll.frame)
        try moving {
            press("view.sidebar", bench)
            press("view.sidebar", bench)
            #expect(view.isSliding && !view.sidebar.isHidden, "떠나는 판도 다 나갈 때까지 보인다")
            let own = try slide(view.sidebar)
            // 한 장면도 그리지 않고 되돌렸으므로 거의 떠난 자리다.
            #expect(own.from < -SidebarView.width / 2 && own.to == -SidebarView.width - 1, "\(own)")
            wait(bench)
            #expect(view.sidebar.isHidden && paper(bench) == before.0 && view.scroll.frame == before.1)
            // 닫다가 다시 열어도 본문은 판의 아래까지 깔려 있다. 비워 두면 종이도 바탕도 없는 띠가 보인다.
            press("view.sidebar", bench)
            wait(bench)
            press("view.sidebar", bench)
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.06))
            press("view.sidebar", bench)
            // 장면을 그리지 않는 곳에서는 판이 아직 제자리라 비워 둘 띠도 없다.
            let left = try slide(view.sidebar).from
            #expect(view.isSliding && view.scroll.frame.minX == (left == 0 ? SidebarView.width + 1 : 0), "\(left)")
            wait(bench)
            #expect(view.scroll.frame.minX == SidebarView.width + 1)
            press("view.sidebar", bench)
            wait(bench)
            press("view.inspector", bench)
            bench.resize(CGSize(width: 1200, height: 700))
            #expect(!view.isSliding && view.scroll.frame.maxX == 1200 - InspectorView.width - 1 && view.inspector.layer?.animation(forKey: "slide") == nil)
        }
    }

    @Test("저절로 접히는 판, 처음 여는 창, 모든 쪽 보기, 다른 보기 설정에서는 움직이지 않는다")
    func staysStill() throws {
        try moving {
            let bench = try open(sidebar: true, inspector: true)
            let view = bench.window.workspace
            #expect(!view.isSliding)
            bench.resize(CGSize(width: 900, height: 700))
            #expect(!view.isSliding && (view.sidebar.isHidden || view.inspector.isHidden))
            press("view.ruler", bench)
            #expect(!view.isSliding)
            press("view.pages.all", bench)
            press("view.sidebar", bench)
            #expect(!view.isSliding)
        }
    }

    @Test("닫는 판에 있던 초점은 움직이기 시작할 때 본문으로 가고, 움직이는 동안 친 글이 들어간다")
    func typesWhileSliding() throws {
        let bench = try open(sidebar: true)
        let (window, view) = (try #require(bench.window.window), bench.window.workspace)
        try bench.pick(.caret("s1/p3@0"))
        bench.window.perform("edit.find")
        view.layoutSubtreeIfNeeded()
        #expect(FocusOrder.holds(view.sidebar, in: window))
        try moving {
            press("view.sidebar", bench)
            #expect(view.isSliding && window.firstResponder === bench.page)
            bench.page.insertText("가", replacementRange: NSRange(location: NSNotFound, length: 0))
            view.layoutSubtreeIfNeeded()
            #expect(view.isSliding && bench.session.paragraphs.first { $0.at == "s1/p3" }?.text.hasPrefix("가") == true)
            wait(bench)
        }
        #expect(view.sidebar.isHidden)
    }

    @Test("폭 맞춤이면 움직이는 동안 배율이 그대로고, 끝난 뒤에 새 폭에 맞는다. 읽던 줄은 화면에 남는다")
    func fitsAfterwards() throws {
        let (bench, still) = (try open(), try open())
        for own in [bench, still] { own.page.fit(.width) }
        let zoom = bench.page.zoom
        press("view.inspector", still)
        try moving {
            press("view.inspector", bench)
            #expect(bench.window.workspace.isSliding && bench.page.zoom == zoom)
            wait(bench)
        }
        #expect(bench.page.zoom < zoom && bench.page.zoom == still.page.zoom)
        #expect(bench.page.visibleRect.intersects(bench.page.viewRect(bench.session.caret).insetBy(dx: -1, dy: 0)))
    }
}
