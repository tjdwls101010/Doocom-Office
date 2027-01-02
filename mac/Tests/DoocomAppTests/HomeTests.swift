import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 홈의 화면: 최근 문서, 새 문서, 템플릿
@MainActor
struct HomeTests {
    private static let long = "[261228 11시보도] 에이전틱 AI 개인정보 처리 안내서 발간 및 현장 간담회 개최 결과 보고(인공지능프라이버시팀).hwp"

    /// 날짜를 다르게 준 진짜 파일들. 앞의 것이 새것이다.
    private func files(_ names: [String]) throws -> [URL] {
        let folder = try temporaryFolder()
        return try names.enumerated().map { index, name in
            let file = folder.appending(path: name)
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("x".utf8).write(to: file)
            try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSinceNow: Double(index) * -100_000)], ofItemAtPath: file.path)
            return file
        }
    }

    private func hold(_ view: HomeView, _ size: CGSize = CGSize(width: 1100, height: 760), _ appearance: NSAppearance.Name = .aqua) -> NSWindow {
        let window = NSWindow(contentRect: CGRect(origin: .zero, size: size), styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: true)
        window.titlebarAppearsTransparent = true
        window.contentView = view
        window.setContentSize(size)
        window.appearance = NSAppearance(named: appearance)
        settle(view)
        return window
    }

    private func settle(_ view: NSView) {
        view.layoutSubtreeIfNeeded()
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
        view.layoutSubtreeIfNeeded()
    }

    private func table(_ view: HomeView) throws -> DocumentTable { try #require(view.descendant(DocumentTable.self)) }
    private func names(_ view: HomeView) throws -> [String] { try table(view).shown.map(\.name) }

    private func press(_ view: NSView, _ code: UInt16, _ text: String) throws { view.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))) }

    /// 머리글을 누른 것과 같다.
    private func sort(_ list: NSTableView, _ key: String) throws {
        let column = try #require(list.tableColumns.first { $0.identifier.rawValue == key })
        let first = try #require(column.sortDescriptorPrototype)
        let now = list.sortDescriptors.first
        list.sortDescriptors = [now?.key == key ? try #require(now?.reversedSortDescriptor as? NSSortDescriptor) : first]
    }

    @Test("첫 줄에 초점을 두고 Return으로 연다. 이름을 쳐서 고르고, 여럿을 골라 한 번에 보이는 차례대로 연다")
    func opening() throws {
        let all = try files(["가.hwpx", "나.hwp", "다.hwp"])
        let view = HomeView(recents: { all })
        let window = hold(view)
        let list = try table(view).list
        #expect(view.start === list && list.selectedRow == 0)
        window.makeFirstResponder(view.start)
        var opened: [[String]] = []
        view.onFiles = { opened.append($0.map(\.lastPathComponent)) }
        try press(list, 0x24, "\r")
        try press(list, 0x25, "ㄷ")
        try press(list, 0x24, "\r")
        list.selectRowIndexes([0, 1], byExtendingSelection: false)
        try press(list, 0x24, "\r")
        #expect(opened == [["가.hwpx"], ["다.hwp"], ["가.hwpx", "나.hwp"]])
        list.deselectAll(nil)
        #expect(list.selectedRow >= 0, "빈 곳을 눌러도 Return이 듣는다")
    }

    @Test("머리글을 누르면 차례가 바뀌고 세 번째에 돌아온다. 그림은 줄이 아니라 제 문서의 것이고, 고른 문서도 따라간다")
    func sorting() throws {
        let picture = FileLook.picture
        defer { FileLook.picture = picture }
        var images: [String: NSImage] = [:]
        FileLook.picture = { url, size, done in
            let own = NSImage(size: size)
            images[url.lastPathComponent] = own
            done(own)
            return {}
        }
        let all = try files(["나.hwpx", "다/가 12.hwp", "가/가 2.hwp"])
        let view = HomeView(recents: { all })
        let window = hold(view)
        let list = try table(view).list
        func check(_ expected: [String], _ note: String) throws {
            settle(view)
            #expect(try names(view) == expected, "\(note)")
            for (row, name) in expected.enumerated() {
                let cell = try #require(list.view(atColumn: 0, row: row, makeIfNecessary: true))
                #expect(cell.descendant(NSImageView.self)?.image === images[name], "\(note): \(name)의 그림")
            }
            #expect(try table(view).shown[list.selectedRow].name == "가 12.hwp", "\(note)")
        }
        list.selectRowIndexes([1], byExtendingSelection: false)
        try check(["나.hwpx", "가 12.hwp", "가 2.hwp"], "받은 차례")
        try sort(list, "name")
        try check(["가 2.hwp", "가 12.hwp", "나.hwpx"], "이름은 숫자를 수로 본다")
        try sort(list, "name")
        try check(["나.hwpx", "가 12.hwp", "가 2.hwp"], "거꾸로")
        try sort(list, "name")
        #expect(list.sortDescriptors.isEmpty)
        try check(["나.hwpx", "가 12.hwp", "가 2.hwp"], "받은 차례로 돌아온다")
        try sort(list, "modified")
        try check(["나.hwpx", "가 12.hwp", "가 2.hwp"], "새것부터")
        try sort(list, "modified")
        try check(["가 2.hwp", "가 12.hwp", "나.hwpx"], "오래된 것부터")
        window.contentView = nil
    }

    @Test("그림은 화면에 있는 줄만 청하고, 굴려서 벗어나면 그만둔다. 문서를 고치면 새로 청한다")
    func pictures() throws {
        let picture = FileLook.picture
        defer { FileLook.picture = picture }
        var (asked, stopped): ([String], [String]) = ([], [])
        FileLook.picture = { url, _, _ in
            asked.append(url.lastPathComponent)
            return { stopped.append(url.lastPathComponent) }
        }
        let all = try files((1...30).map { "문서 \($0).hwpx" })
        let view = HomeView(recents: { all })
        let window = hold(view)
        #expect(asked.contains("문서 1.hwpx") && !asked.contains("문서 30.hwpx") && stopped.isEmpty)
        let list = try table(view).list
        list.scrollRowToVisible(29)
        settle(view)
        #expect(asked.contains("문서 30.hwpx") && stopped.contains("문서 1.hwpx") && !stopped.contains("문서 30.hwpx"))
        let before = asked.count
        try FileManager.default.setAttributes([.modificationDate: Date.now], ofItemAtPath: all[29].path)
        view.reload()
        settle(view)
        #expect(asked.dropFirst(before).contains("문서 30.hwpx"))
        window.contentView = nil
    }

    @Test("그림을 받지 못하면 한 번 더 청한다. 업데이트한 바로 뒤에는 시스템이 우리의 확장을 모른다")
    func askingAgain() throws {
        let (picture, patience) = (FileLook.picture, NameCell.patience)
        defer { (FileLook.picture, NameCell.patience) = (picture, patience) }
        NameCell.patience = 0.1
        var asked = 0
        let image = NSImage(size: CGSize(width: 26, height: 36))
        FileLook.picture = { _, _, done in
            asked += 1
            if asked == 2 { done(image) }
            return {}
        }
        let all = try files(["가.hwpx"])
        let view = HomeView(recents: { all })
        let window = hold(view)
        for _ in 0..<50 where asked < 2 { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.3))
        #expect(try asked == 2 && table(view).list.view(atColumn: 0, row: 0, makeIfNecessary: false)?.descendant(NSImageView.self)?.image === image)
        window.contentView = nil
    }

    @Test("없어진 파일은 흐리게 남고 목록에서 제거할 수 있다. 오른쪽 단추의 메뉴는 고른 것 모두에 닿고, 파일은 지우지 않는다")
    func missing() throws {
        let reveal = FileLook.reveal
        defer { FileLook.reveal = reveal }
        var revealed: [String] = []
        FileLook.reveal = { revealed += $0.map(\.lastPathComponent) }
        var all = try files(["가.hwpx", "나.hwp", "다.hwp"])
        let view = HomeView(recents: { all })
        let window = hold(view)
        let (own, list) = (try table(view), try table(view).list)
        func menu() throws -> [NSMenuItem] {
            let menu = try #require(list.menu)
            menu.delegate?.menuNeedsUpdate?(menu)
            return menu.items
        }
        func act(_ title: String) throws {
            let item = try #require(try menu().first { $0.title == title })
            _ = NSApplication.shared.sendAction(try #require(item.action), to: item.target, from: item)
        }
        #expect(try menu().map(\.title) == ["열기", "Finder에서 보기", "", "목록에서 제거"])
        list.selectRowIndexes([0, 2], byExtendingSelection: false)
        var opened: [String] = []
        view.onFiles = { opened += $0.map(\.lastPathComponent) }
        try act("열기")
        try act("Finder에서 보기")
        #expect(opened == ["가.hwpx", "다.hwp"] && revealed == opened)
        try FileManager.default.removeItem(at: all[1])
        NotificationCenter.default.post(name: NSWindow.didBecomeKeyNotification, object: window)
        #expect(own.shown.map(\.isMissing) == [false, true, false] && list.selectedRowIndexes == [0, 2], "돌아오면 다시 본다")
        list.selectRowIndexes([1], byExtendingSelection: false)
        #expect(try menu().map(\.isEnabled) == [false, false, false, true])
        settle(view)
        #expect((list.view(atColumn: 2, row: 1, makeIfNecessary: true) as? NSTableCellView)?.textField?.stringValue == "파일 없음")
        view.onRemove = { gone in all.removeAll { gone.contains($0) } }
        try act("목록에서 제거")
        #expect(try names(view) == ["가.hwpx", "다.hwp"])
        list.selectRowIndexes([0, 1], byExtendingSelection: false)
        let kept = all
        try act("목록에서 제거")
        #expect(own.isHidden && kept.allSatisfy { FileManager.default.fileExists(atPath: $0.path) })
        #expect(view.descendants(Label.self).contains { $0.stringValue == "최근 문서 없음" && !$0.isHidden })
    }

    @Test("수정일은 Finder처럼 적는다")
    func dates() throws {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = try #require(TimeZone(identifier: "Asia/Seoul"))
        func date(_ text: String) throws -> Date { try Date(text, strategy: .iso8601) }
        let now = try date("2027-01-02T00:30:00+09:00")
        for (at, told) in [("2027-01-02T00:05:00+09:00", "오늘 오전 12:05"), ("2027-01-01T14:20:00+09:00", "어제 오후 2:20"), ("2026-12-31T23:59:00+09:00", "2026년 12월 31일"), ("2027-01-03T09:00:00+09:00", "1월 3일")] {
            #expect(DocumentEntry(file: URL(filePath: "/가.hwp"), modified: try date(at)).told(now: now, calendar) == told)
        }
        #expect(DocumentEntry(file: URL(filePath: "/가.hwp"), modified: nil).told(now: now, calendar) == "")
    }

    @Test("새 문서 카드는 좁으면 템플릿부터 빠지고, 화살표로 오가며 Return으로 연다. 최근 문서가 없으면 빈 문서가 첫 초점이다")
    func tiles() throws {
        let view = HomeView(recents: { [] })
        let window = hold(view)
        func shown() -> [String] { view.descendant(NewTiles.self)?.descendants(NSButton.self).filter { !$0.isHidden }.map(\.title) ?? [] }
        #expect(shown() == ["빈 문서", "빈 문서(가로)"] + Template.all.map(\.name))
        var made: [String] = []
        view.onNew = { made.append($0.name) }
        view.onTemplate = { made.append($0.key) }
        let first = try #require(view.start as? NSButton)
        #expect(first.title == "빈 문서")
        window.makeFirstResponder(first)
        for _ in 0..<3 {
            try press(try #require(window.firstResponder as? NSView), 0x24, "\r")
            try press(try #require(window.firstResponder as? NSView), 0x7C, "\u{F703}")
        }
        #expect(made == ["빈 문서", "빈 문서(가로)", Template.all[0].key])
        window.setContentSize(NSSize(width: 640, height: 700))
        settle(view)
        #expect(shown() == ["빈 문서", "빈 문서(가로)", Template.all[0].name])
    }

    @Test("목록이 주인공이다: 높이 900에서 절반을 넘고, 낮은 윈도우에서는 새 문서 카드가 먼저 물러난다")
    func room() throws {
        let all = try files(["가.hwpx", "나.hwp"])
        let view = HomeView(recents: { all })
        let window = hold(view, CGSize(width: 1240, height: 900))
        #expect(try table(view).frame.height > 450)
        window.setContentSize(NSSize(width: 640, height: 400))
        settle(view)
        #expect(try table(view).frame.height > 180 && view.descendant(NewTiles.self)?.isHidden == true)
        #expect(Screen.faults(in: view).isEmpty, "\(Screen.faults(in: view))")
        #expect(try table(view).list.tableColumns.filter { !$0.isHidden }.map(\.title) == ["이름", "수정일"])
    }

    @Test("왼쪽에서 고르면 오른쪽이 바뀌고 초점은 왼쪽에 남는다. Return을 누르면 들어간다")
    func places() throws {
        let all = try files(["가.hwpx"])
        let view = HomeView(recents: { all })
        let window = hold(view)
        let side = try #require(view.descendant(HomeSidebar.self))
        window.makeFirstResponder(side.list)
        try press(side.list, 0x7D, String(UnicodeScalar(NSDownArrowFunctionKey)!))
        #expect(view.place == .templates && window.firstResponder === side.list)
        try press(side.list, 0x24, "\r")
        #expect(window.firstResponder === view.descendant(TemplateGallery.self)?.start)
        window.makeFirstResponder(side.list)
        try press(side.list, 0x0F, "ㅊ")
        #expect(view.place == .recents && view.descendant(TemplateGallery.self) == nil)
    }

    @Test("최근 문서를 30개까지 기억한다. 사람이 정한 수가 있으면 그것을 따른다")
    func recentCount() {
        let chosen = UserDefaults.standard.persistentDomain(forName: UserDefaults.globalDomain)?["NSRecentDocumentsLimit"] as? Int
        #expect(DocumentController().maximumRecentDocumentCount == chosen ?? 30)
    }

    /// 성진이 보고 정하는 그림들
    @Test("상태 판")
    func boards() throws {
        let usual = try files(["2027년 업무 추진 계획.hwpx", "보도자료/" + Self.long, "출장 보고서(부산).hwpx", "받은 양식/강사카드 양식.hwp", "회의록/12월 정례회의 결과.hwpx", "예산 집행 내역.hwpx", "협조 요청 공문.hwp"])
        let many = usual + (try files((1...23).map { "\(2026 - $0 / 6)년 \($0 % 12 + 1)월 정례회의 결과.hwpx" }))
        let gone = many[3]
        try FileManager.default.removeItem(at: gone)
        TemplatePictures.loadAll {}
        let end = Date(timeIntervalSinceNow: 20)
        while TemplatePictures.known.count < Template.all.count, Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) }
        for (look, appearance) in Screen.appearances {
            for (name, recents, size) in [("30", many, CGSize(width: 1240, height: 900)), ("7", usual, CGSize(width: 1100, height: 760)), ("1", [usual[0]], CGSize(width: 1100, height: 760)), ("0", [], CGSize(width: 1100, height: 760)), ("640", many, CGSize(width: 640, height: 700)), ("낮음", many, CGSize(width: 640, height: 400))] {
                let view = HomeView(recents: { recents })
                let window = hold(view, size, appearance)
                #expect(Screen.faults(in: view).isEmpty, "\(name): \(Screen.faults(in: view))")
                try Screen.shoot(view, "홈-\(name)-\(look)")
                guard ["7", "640"].contains(name) else { continue }
                view.show(.templates)
                settle(view)
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.6))
                #expect(Screen.faults(in: view).isEmpty, "템플릿 \(name): \(Screen.faults(in: view))")
                try Screen.shoot(view, "홈-템플릿-\(name)-\(look)")
                window.contentView = nil
            }
        }
    }
}
