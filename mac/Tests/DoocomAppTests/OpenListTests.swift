import AppKit
import DesignSystem
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 사이드바의 맨 위에 있는 열린 문서의 목록
@MainActor
@Suite(.serialized)
final class OpenListTests {
    private var documents: [HancomDocument] = []
    private let old = (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing)

    init() {
        _ = NSApplication.shared
        NSWindow.allowsAutomaticWindowTabbing = false
        KeyboardNavigation.isOn = { false }
        Activity.isActive = { _ in true }
        Tabs.windows = { [unowned self] in MainActor.assumeIsolated { self.documents.compactMap { $0.windowControllers.first?.window } } }
        Tabs.candidates = { [] }
    }

    private func end() {
        for own in documents { own.close() }
        documents = []
        (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing) = old
    }

    /// 이 이름들의 문서를 차례대로 한 윈도우의 탭으로 연다. `/`가 있으면 폴더째다.
    private func open(_ names: [String]) throws -> [DocumentWindowController] {
        let folder = try temporaryFolder()
        for name in names {
            let url = folder.appending(path: name)
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
            let own = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
            own.recovery = nil
            own.makeWindowControllers()
            if let last = documents.last { Tabs.insert(window(last), after: window(last)); Tabs.insert(window(own), after: window(last)) }
            documents.append(own)
        }
        documents.first.map { Tabs.select(window($0)) }
        return documents.map(controller)
    }

    private func controller(_ own: NSDocument) -> DocumentWindowController { own.windowControllers.first as! DocumentWindowController }
    private func window(_ own: NSDocument) -> NSWindow { controller(own).window! }
    private func list(_ own: DocumentWindowController) -> OpenList {
        own.refreshNow()
        own.workspace.layoutSubtreeIfNeeded()
        return own.workspace.sidebar.open
    }
    private func shown(_ own: DocumentWindowController) -> [String] { list(own).table.dataSource.flatMap { $0 as? OpenTable }?.all.map { $0.name + ($0.hint.map { " (\($0))" } ?? "") } ?? [] }
    private func marks(_ own: DocumentWindowController) -> [OpenDocument.Mark?] { (list(own).table.dataSource as? OpenTable)?.all.map(\.mark) ?? [] }

    @Test("문서가 하나면 목록이 없고, 둘부터 차례대로 보인다. 이름이 같으면 확장자나 폴더로 가린다")
    func names() throws {
        defer { end() }
        let all = try open(["보고서.hwpx"])
        #expect(list(all[0]).isHidden && list(all[0]).frame.height == 0)
        let more = try open(["보고서.hwp", "작년/계획.hwpx", "올해/계획.hwpx", "회의록.hwpx"])
        #expect(shown(more[0]) == ["보고서 (hwpx)", "보고서 (hwp)", "계획 (작년)", "계획 (올해)", "회의록"])
        #expect(!list(more[0]).isHidden && list(more[0]).table.selectedRow == 0)
        // 다른 탭에서도 같은 목록이고 제 줄이 골라져 있다.
        Tabs.select(window(documents[3]))
        #expect(shown(more[3]) == shown(more[0]) && list(more[3]).table.selectedRow == 3)
        // 하나만 남으면 다시 숨는다.
        for own in documents[1...] { own.close() }
        documents.removeLast(4)
        #expect(list(all[0]).isHidden && shown(all[0]).isEmpty)
    }

    @Test("뒤의 탭에서 바뀐 이름과 저장 상태가 앞의 목록에 바로 나온다")
    func following() throws {
        defer { end() }
        let all = try open(["가.hwpx", "나.hwpx", "다.hwpx"])
        #expect(marks(all[0]) == [nil, nil, nil])
        all[1].pageView.insertText("고친 글", replacementRange: NSRange(location: NSNotFound, length: 0))
        all[1].refreshNow()
        #expect(marks(all[0]) == [nil, .unsaved, nil])
        let place = documents[1].fileURL!.deletingLastPathComponent().appending(path: "새 이름.hwpx")
        documents[1].fileURL = place
        all[1].refreshNow()
        #expect(shown(all[0]) == ["가", "새 이름", "다"])
        documents[1].updateChangeCount(.changeCleared)
        all[1].refreshNow()
        #expect(marks(all[0]) == [nil, nil, nil])
        // 차례가 바뀌거나 하나가 빠져도 그렇다.
        Tabs.insert(window(documents[2]), at: 0, with: window(documents[0]))
        #expect(shown(all[0]) == ["다", "가", "새 이름"] && list(all[0]).table.selectedRow == 1)
        Tabs.detach(window(documents[1]))
        #expect(shown(all[0]) == ["다", "가"] && shown(all[1]).isEmpty)
    }

    @Test("줄에 마우스를 올리면 파일의 자리와 마지막으로 저장한 때가 나오고, 그 뒤로 고쳤으면 그렇다고 말한다")
    func detail() throws {
        defer { end() }
        let all = try open(["가.hwpx", "나.hwpx"])
        let at = try #require(Calendar(identifier: .gregorian).date(from: DateComponents(year: 2026, month: 12, day: 29, hour: 14, minute: 20)))
        let path = try #require(documents[1].fileURL).path
        try FileManager.default.setAttributes([.modificationDate: at], ofItemAtPath: path)
        try documents[1].revert(toContentsOf: URL(filePath: path), ofType: DocumentController.type)
        func tip() throws -> [String] { try #require((list(all[0]).table.view(atColumn: 0, row: 1, makeIfNecessary: true) as? OpenRow)?.toolTip).components(separatedBy: "\n") }
        #expect(try tip() == [(path as NSString).abbreviatingWithTildeInPath, "2026년 12월 29일 오후 2:20에 저장"])
        controller(documents[1]).pageView.insertText("고침", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller(documents[1]).refreshNow()
        #expect(try tip() == [(path as NSString).abbreviatingWithTildeInPath, "2026년 12월 29일 오후 2:20에 저장 · 고친 내용 있음"])
        #expect(OpenDocument(id: ObjectIdentifier(self), name: "빈 문서", mark: .toCheck(3)).detail == "아직 저장한 적이 없는 문서\n확인할 곳 3개")
    }

    @Test("줄을 고르면 그 문서로 가고 초점은 본문에 있다. 화살표와 Return으로도 가고, ⎋는 본문으로 돌아온다")
    func picking() throws {
        defer { end() }
        let all = try open(["가.hwpx", "나.hwpx", "다.hwpx"])
        let table = list(all[0]).table
        let source = try #require(table.dataSource as? OpenTable)
        source.pick(1)
        #expect(Tabs.isShown(window(documents[1])) && window(documents[1]).firstResponder === all[1].pageView)
        Tabs.select(window(documents[0]))
        window(documents[0]).makeFirstResponder(table)
        table.selectRowIndexes([2], byExtendingSelection: false)
        #expect(Tabs.isShown(window(documents[0])), "화살표만으로는 가지 않는다")
        let enter = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 0x24))
        source.keyDown(with: enter)
        #expect(Tabs.isShown(window(documents[2])))
        // 돌아오면 제 줄이 골라져 있다.
        Tabs.select(window(documents[0]))
        #expect(list(all[0]).table.selectedRow == 0)
        window(documents[0]).makeFirstResponder(table)
        source.cancelOperation(nil)
        #expect(window(documents[0]).firstResponder === all[0].pageView)
        // 줄마다 이름과 상태와 몇째인지를 읽는다.
        let row = try #require(table.view(atColumn: 0, row: 1, makeIfNecessary: true) as? OpenRow)
        #expect(row.accessibilityLabel() == "나, 3개 가운데 2번째" && row.accessibilityCustomActions()?.first?.name == "닫기")
        let menu = try #require(source.menuOf(source.all[1].id))
        #expect(menu.items.map(\.title) == ["새로운 윈도우로 탭 이동", "", "탭 닫기", "다른 탭 닫기", "", "이름 변경…", "파일 경로 복사", "Finder에서 보기"])
        let popUp = DocumentWindowController.popUp
        defer { DocumentWindowController.popUp = popUp }
        var opened: [String] = []
        DocumentWindowController.popUp = { own, _, _ in opened = own.items.map(\.title) }
        all[0].workspace.sidebar.open.onAdd(table)
        #expect(opened == ["새 문서", "템플릿에서 새로 만들기…", "열기…"])
        source.onClose(source.all[1].id)
        #expect(documents[1].windowControllers.isEmpty && shown(all[0]) == ["가", "다"])
        documents.remove(at: 1)
    }

    @Test("macOS의 탭 막대는 사이드바를 끄거나 접혀도 늘 감춘다. 종이의 읽던 줄은 남는다")
    func bar() throws {
        defer { end() }
        let all = try open(["가.hwpx", "나.hwpx"])
        func bars(_ own: DocumentWindowController) -> [Bool] {
            own.refreshNow()
            return own.window?.titlebarAccessoryViewControllers.map { !$0.isHidden } ?? []
        }
        #expect(bars(all[0]) == [false] && bars(all[1]) == [false])
        let page = all[0].pageView.pagePoint(all[0].pageView.visibleRect.origin)
        all[0].change { $0.sidebar = false }
        #expect(bars(all[0]) == [false] && bars(all[1]) == [false])
        all[0].change { $0.sidebar = true }
        all[0].workspace.layoutSubtreeIfNeeded()
        #expect(bars(all[0]) == [false] && bars(all[1]) == [false])
        let now = all[0].pageView.pagePoint(all[0].pageView.visibleRect.origin)
        #expect(now.page == page.page && abs(now.point.y - page.point.y) < 2)
        // 떼면 막대도 목록도 없다.
        Tabs.detach(window(documents[1]))
        #expect(bars(all[0]).isEmpty && bars(all[1]).isEmpty)
    }

    @Test("목록은 사이드바의 40%까지 자라고 넘치면 안에서 구른다. 탭을 바꿔도 굴려 둔 자리가 같다")
    func growing() throws {
        defer { end() }
        let all = try open((1...14).map { "문서 \($0).hwpx" })
        for own in all { own.window?.setContentSize(NSSize(width: 1100, height: 600)) }
        let first = list(all[0])
        #expect(first.frame.height <= (all[0].workspace.sidebar.bounds.height * 0.4).rounded() && first.frame.height > 150, "\(first.frame)")
        let scroll = try #require(first.table.enclosingScrollView)
        scroll.contentView.scroll(to: NSPoint(x: 0, y: 84))
        Tabs.select(window(documents[4]))
        #expect(all[4].workspace.sidebar.open.table.enclosingScrollView?.contentView.bounds.minY == 84 && all[4].workspace.sidebar.open.frame.height == first.frame.height)
        // 밖에 있던 문서로 가면 그 줄이 보인다. 새로 연 것도 그렇다.
        func isSeen(_ index: Int) -> Bool {
            let table = list(all[index]).table
            return table.visibleRect.insetBy(dx: 0, dy: -1).contains(table.rect(ofRow: table.selectedRow)) && table.selectedRow == index
        }
        for index in [13, 0, 9] {
            Tabs.select(window(documents[index]))
            #expect(isSeen(index), "\(index)")
        }
        let last = try open(["맨 뒤.hwpx"])
        Tabs.insert(window(documents[14]), at: 14, with: window(documents[0]))
        Tabs.select(window(documents[14]))
        let table = list(last[14]).table
        #expect(table.selectedRow == 14 && table.visibleRect.insetBy(dx: 0, dy: -1).contains(table.rect(ofRow: 14)))
        // 굴려서 보는 중이면 다른 탭을 닫거나 옮겨도 그 자리에 있다.
        Tabs.select(window(documents[0]))
        let (one, clip) = (list(all[0]).table, try #require(list(all[0]).table.enclosingScrollView?.contentView))
        clip.scroll(to: NSPoint(x: 0, y: 140))
        documents[12].close()
        documents.remove(at: 12)
        all[0].workspace.layoutSubtreeIfNeeded()
        #expect(clip.bounds.minY == 140 && one.numberOfRows == 14 && one.selectedRow == 0)
        Tabs.insert(window(documents[13]), at: 11, with: window(documents[0]))
        all[0].workspace.layoutSubtreeIfNeeded()
        #expect(clip.bounds.minY == 140)
        // 줄이 모자라면 굴릴 수 있는 만큼이다.
        clip.scroll(to: NSPoint(x: 0, y: CGFloat(14) * OpenTable.rowHeight - clip.bounds.height))
        documents[13].close()
        documents.remove(at: 13)
        all[0].workspace.layoutSubtreeIfNeeded()
        #expect(clip.bounds.maxY <= CGFloat(13) * OpenTable.rowHeight + 0.5 && one.numberOfRows == 13)
    }

    /// 큰 문서로 바꾸는 데 걸리는 시간: `DOOCOM_LARGE=문서의 경로`를 주고 돌린다. 화면에 내보내는 시간은 들지 않는다.
    @Test("큰 문서로 바꾸면 첫 화면을 그릴 때까지 0.1초 안이다", .enabled(if: ProcessInfo.processInfo.environment["DOOCOM_LARGE"] != nil))
    func switching() throws {
        defer { end() }
        let all = try open(["가.hwpx"])
        let large = try HancomDocument(contentsOf: URL(filePath: ProcessInfo.processInfo.environment["DOOCOM_LARGE"]!), ofType: DocumentController.type)
        large.recovery = nil
        large.makeWindowControllers()
        documents.append(large)
        Tabs.insert(window(large), after: window(documents[0]))
        for own in documents { window(own).setContentSize(NSSize(width: 1240, height: 820)) }
        let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 2480, pixelsHigh: 1640, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        image.size = CGSize(width: 1240, height: 820)
        var times: [Double] = []
        for _ in 0..<20 {
            Tabs.select(window(documents[0]))
            all[0].refreshNow()
            let start = ProcessInfo.processInfo.systemUptime
            Tabs.select(window(large))
            controller(large).refreshNow()
            let view = controller(large).workspace
            view.layoutSubtreeIfNeeded()
            view.cacheDisplay(in: view.bounds, to: image)
            times.append(ProcessInfo.processInfo.systemUptime - start)
        }
        print("바꾸기(\(controller(large).session.pageCount)쪽): \(times.sorted().map { String(format: "%.0f", $0 * 1000) }.joined(separator: " "))ms")
        #expect(times.sorted()[18] < 0.1)
    }

    @Test("상태 판")
    func looks() throws {
        defer { end() }
        let long = "2026년 하반기 민원 처리 기간 단축을 위한 전자 접수 창구 운영 세부 추진 계획(안) 최종 수정본"
        for (count, names) in [(1, ["보고서.hwpx"]), (2, ["보고서.hwpx", "회의록.hwpx"]), (5, ["추진 계획.hwpx", "\(long).hwpx", "작년/회의록.hwpx", "올해/회의록.hwpx", "보고서.hwp"]), (30, (1...30).map { "문서 \($0).hwpx" })] {
            let all = try open(names)
            for own in all { own.window?.setContentSize(NSSize(width: 1240, height: 820)) }
            let sidebar = all[0].workspace.sidebar
            _ = list(all[0])
            if count == 5 {
                let source = try #require(sidebar.open.table.dataSource as? OpenTable)
                var now = source.all
                let marks: [OpenDocument.Mark?] = [nil, .unsaved, .toCheck(3), .working, .news]
                for (index, mark) in marks.enumerated() { now[index].mark = mark }
                sidebar.open.show(now, current: now[0].id)
            }
            for (look, appearance) in Screen.appearances {
                all[0].window?.appearance = NSAppearance(named: appearance)
                try Screen.shoot(all[0].workspace, "열린 문서-\(count)-\(look)")
            }
            #expect(Screen.faults(in: sidebar.open).isEmpty, "\(count): \(Screen.faults(in: sidebar.open))")
            documents.forEach { $0.close() }
            documents = []
        }
    }
}
