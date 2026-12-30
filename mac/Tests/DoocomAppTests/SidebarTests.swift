import AppKit
import DesignSystem
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 사이드바의 아래에 있는 설정 단추
@MainActor
@Suite(.serialized)
struct SidebarTests {
    /// 개요와 쪽과 찾은 것이 모두 화면을 넘는 문서
    private func long() throws -> Bench {
        let session = try EngineSession(newDocument: "hwpx")
        let text = (1...120).map { "제목 \($0)" }.joined(separator: "\n")
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string(text)])])
        try session.run([EngineOperation("style.apply", ["from": "s1/p1", "to": "s1/p120", "style": "개요 1"])])
        let bench = Bench(session, view: ViewOptions(sidebar: true))
        bench.resize(CGSize(width: 1000, height: 560))
        return bench
    }

    private func gear(_ bench: Bench) -> ToolButton { bench.window.workspace.sidebar.subviews.compactMap { $0 as? ToolButton }.first! }
    private func line(_ bench: Bench) -> CGFloat { bench.window.workspace.sidebar.subviews.compactMap { $0 as? Hairline }.first!.alphaValue }
    private func scroll(_ sidebar: SidebarView) -> NSScrollView { sidebar.descendants(NSScrollView.self).first { !$0.isHiddenOrHasHiddenAncestor && $0.documentView is NSTableView && $0 !== sidebar.open.table.enclosingScrollView }! }

    @Test("어느 장에서도 단추는 같은 자리에 있고, 끝까지 굴리면 마지막 줄이 단추의 위에서 다 보인다. 더 있을 때만 선이 있다")
    func settings() throws {
        let bench = try long()
        let sidebar = bench.window.workspace.sidebar
        let place = gear(bench).frame
        #expect(place.minX == 8 && place.maxY <= sidebar.bounds.maxY)
        for pane in [SidebarView.Pane.outline, .pages, .find, .history] {
            sidebar.select(pane)
            if pane == .find { sidebar.find.start(with: "제목"); sidebar.find.search() }
            if pane == .history { for own in 0..<30 { try bench.session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string("\(own)")])]) } }
            bench.settle()
            sidebar.reload()
            sidebar.layoutSubtreeIfNeeded()
            let own = scroll(sidebar)
            let table = own.documentView as! NSTableView
            #expect(gear(bench).frame == place, "\(pane)")
            #expect(table.frame.height > own.contentSize.height, "\(pane): 넘치지 않으면 볼 것이 없다")
            table.scrollRowToVisible(0)
            #expect(line(bench) == 1, "\(pane)")
            table.scrollRowToVisible(table.numberOfRows - 1)
            #expect(line(bench) == 0, "\(pane)")
            let last = sidebar.convert(table.rect(ofRow: table.numberOfRows - 1), from: table)
            #expect(!last.intersects(place) && sidebar.convert(own.bounds, from: own).contains(last.insetBy(dx: 1, dy: 1)), "\(pane)")
        }
    }

    @Test("가장 작은 윈도우에서 문서 목록과 찾기의 칸들이 함께 있어도 단추가 눌리지 않는다. 닫았다 열어도 선이 맞다")
    func small() throws {
        let bench = try long()
        let sidebar = bench.window.workspace.sidebar
        bench.window.perform("view.sidebar")
        bench.settle()
        sidebar.reload()
        bench.window.perform("view.sidebar")
        bench.settle()
        #expect(!sidebar.isHiddenOrHasHiddenAncestor && line(bench) == 1)
        // 다른 문서가 열려 목록이 위를 차지했다.
        for height in [227.0, 160.0] {
            let holder = NSView(frame: CGRect(x: 0, y: 0, width: SidebarView.width, height: height))
            holder.addSubview(sidebar)
            sidebar.translatesAutoresizingMaskIntoConstraints = true
            sidebar.frame = CGRect(x: 0, y: 0, width: SidebarView.width, height: height)
            for pane in [SidebarView.Pane.outline, .find] {
                sidebar.select(pane)
                holder.layoutSubtreeIfNeeded()
                let own = gear(bench).frame
                #expect(own.height == Height.control && own.maxY <= height && sidebar.subviews.compactMap { $0 as? Hairline }.first?.frame.height == 1, "\(height) \(pane) \(own)")
            }
        }
    }

    @Test("Tab으로 마지막에 닿고, 이름과 단축키를 말한다")
    func reach() throws {
        let bench = try long()
        let sidebar = bench.window.workspace.sidebar
        #expect(FocusOrder.stops(in: sidebar).last === gear(bench))
        #expect(gear(bench).accessibilityLabel() == "설정")
        #expect(gear(bench).toolTip == "설정  ⌘,")
    }
}
