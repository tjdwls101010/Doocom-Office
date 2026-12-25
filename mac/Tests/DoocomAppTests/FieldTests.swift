import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 누름틀, 책갈피, 하이퍼링크를 진짜 문서에서 넣고 고치고 없앤다. `LinkTarget`의 주입점을 바꾸므로 차례로 돈다.
@MainActor
@Suite(.serialized)
struct FieldTests {
    /// 커서를 두면 그 필드 안인 곳
    nonisolated static let link = "s1/p5@8", click = "s1/p12@10", mark = "s1/p13@2"

    static func addFields(to session: EngineSession) throws {
        try session.run([
            // "지금까지는 Mac에서"의 Mac
            EngineOperation("field.hyperlink", ["from": "s1/p5@6", "to": "s1/p5@9", "kind": "web", "target": "https://www.korea.kr"]),
            EngineOperation("field.click_here", ["at": "s1/p12", "guide": "담당자의 이름", "name": "담당자"]),
            EngineOperation("field.bookmark", ["at": "s1/p13@0", "to": "s1/p13@4", "name": "마무리"]),
            EngineOperation("field.bookmark", ["at": "s1/p8", "name": "효과"]),
        ])
    }

    private func bench(_ at: String = "s1/p3@0") throws -> Bench {
        let session = try Report.make()
        try Self.addFields(to: session)
        let own = Bench(session)
        own.resize(CGSize(width: 1240, height: 900))
        try own.pick(.caret(at))
        return own
    }

    @Test("채우지 않은 누름틀에서도 ⌥→와 ⌥←로 빠져나온다")
    func wordsThroughGuide() throws {
        let own = try bench(Self.click)
        let inside = own.session.caretOffset
        own.page.doCommand(by: #selector(NSResponder.moveWordRight(_:)))
        #expect(own.session.place?.to != "s1/p12@\(inside)", "뒤로 나간다")
        try own.pick(.caret(Self.click))
        own.page.doCommand(by: #selector(NSResponder.moveWordLeft(_:)))
        #expect(own.session.place?.to.hasPrefix("s1/p12@") == true && own.session.caretOffset < inside, "앞으로 나간다")
    }

    private func open(_ command: CommandID, in bench: Bench) throws -> (DialogController, Hand) {
        bench.window.perform(command)
        let dialog = try #require(bench.window.dialog, "\(command)이 열리지 않았다")
        return (dialog, Hand(view: dialog.view))
    }

    private func field(_ kind: String, _ bench: Bench) throws -> FieldEntry { try #require(bench.session.fields.first { $0.kind == kind }) }

    // MARK: 넣기

    @Test("고른 글에 링크를 걸고, 고른 글이 없으면 보일 글을 넣는다")
    func insertLink() throws {
        let bench = try Bench.report(.text("s1/p5", 0, 5))
        let before = try bench.snapshot()
        let (dialog, hand) = try open("insert.hyperlink", in: bench)
        #expect(hand.shown("보일 글") == nil && hand.shown("연결할 곳") == "웹 주소")
        try hand.set("주소", " www.example.com/가 ")
        dialog.confirm()
        #expect(bench.window.dialog == nil)
        let made = try field("hyperlink", bench)
        #expect(made.text == "지금까지는" && made.link == "web" && made.target == "https://www.example.com/가")
        #expect(bench.session.undo())
        try bench.pick(.text("s1/p5", 0, 5))
        #expect(Bench.changes(before, try bench.snapshot()).isEmpty)

        try bench.pick(.caret("s1/p9@0"))
        let (second, other) = try open("insert.hyperlink", in: bench)
        try other.set("연결할 곳", "전자 우편")
        try other.set("주소", "mailto:someone@example.com")
        try other.set("보일 글", "문의")
        second.confirm()
        let mail = try field("hyperlink", bench)
        #expect(mail.text == "문의" && mail.link == "mail" && mail.target == "someone@example.com")
        #expect(bench.session.undo() && bench.session.fields.isEmpty)
    }

    @Test("주소가 비었으면 까닭이 대화상자에 보이고 문서는 그대로다")
    func emptyAddress() throws {
        let bench = try Bench.report(.text("s1/p5", 0, 5))
        let (dialog, _) = try open("insert.hyperlink", in: bench)
        dialog.confirm()
        #expect(bench.window.dialog != nil && bench.session.fields.isEmpty)
        dialog.close()
    }

    @Test("책갈피는 고른 글을 두르거나 커서 자리에 놓이고, 하이퍼링크와 찾아가기가 그 이름을 안다")
    func bookmarks() throws {
        let bench = try Bench.report(.text("s1/p5", 0, 5))
        let (dialog, hand) = try open("insert.bookmark", in: bench)
        try hand.set("이름", "배경")
        dialog.confirm()
        #expect(try field("bookmark", bench).text == "지금까지는")
        try bench.pick(.caret("s1/p9@3"))
        let (point, name) = try open("insert.bookmark", in: bench)
        try name.set("이름", "배경")
        point.confirm()
        #expect(bench.window.dialog != nil, "같은 이름은 거절한다")
        try name.set("이름", "받은 자리")
        point.confirm()
        #expect(bench.session.fields.map(\.name) == ["배경", "받은 자리"] && bench.session.fields.last?.text == "")

        try bench.pick(.text("s1/p3", 0, 2))
        let (link, target) = try open("insert.hyperlink", in: bench)
        try target.set("연결할 곳", "이 문서의 책갈피")
        try target.set("책갈피", "받은 자리")
        link.confirm()
        #expect(try field("hyperlink", bench).target == "받은 자리")

        let (goTo, place) = try open("edit.go-to", in: bench)
        try place.set("책갈피", "배경")
        goTo.confirm()
        #expect(bench.window.dialog == nil)
        #expect(bench.session.field?.name == "배경")
        // 링크를 열면 가리키는 책갈피로 간다.
        bench.window.openLink(try field("hyperlink", bench))
        bench.window.refreshNow()
        #expect(bench.window.state.field?.name == "받은 자리")
        bench.window.perform("field.bookmark.remove")
        #expect(bench.session.fields.map(\.name) == ["", "배경"], "빈 이름은 앞에 있는 하이퍼링크다")
    }

    @Test("누름틀을 넣고 거기에 치면 안내문이 사라진다")
    func insertClickHere() throws {
        let bench = try Bench.report(.caret("s1/p9@0"))
        let (dialog, hand) = try open("insert.click-here", in: bench)
        try hand.set("안내문", "부서")
        try hand.set("필드 이름", "부서 이름")
        dialog.confirm()
        #expect(try field("click_here", bench).name == "부서 이름")
        #expect(bench.value("field.format", "set.guide") == "부서" && bench.value("field.format", "set.form_editable") == true)
        bench.page.insertText("총무과", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(try field("click_here", bench).text == "총무과")
        #expect(bench.session.undo() && bench.session.undo() && bench.session.fields.isEmpty)
    }

    // MARK: 고치기

    nonisolated static let edits: [(command: String, at: String, field: String, before: String, input: String, path: String, after: JSONValue, along: [String])] = [
        ("field.link.edit", link, "주소", "https://www.korea.kr", "www.example.com", "field.format.target", "https://www.example.com", ["필드"]),
        ("field.link.edit", link, "보일 글", "Mac", "맥", "필드", nil, ["글"]),
        ("field.click-here.edit", click, "안내문", "담당자의 이름", "성명", "field.format.guide", "성명", ["글"]),
        ("field.click-here.edit", click, "메모", "", "한글로 씁니다", "field.format.memo", "한글로 씁니다", []),
        ("field.click-here.edit", click, "필드 이름", "담당자", "책임자", "field.format.name", "책임자", ["필드"]),
        ("field.click-here.edit", click, "양식 모드에서 고칠 수 있게", "켬", "", "field.format.form_editable", false, []),
        ("field.bookmark.edit", mark, "이름", "마무리", "끝", "field.format.name", "끝", ["필드"]),
    ].map { ($0.0, $0.1, $0.2, $0.3, $0.4, $0.5, $0.6 ?? .null, $0.7) }

    @Test("고치기 대화상자는 지금 값을 보이고, 하나를 바꾸면 그것만 바뀌고, 한 번에 되돌려진다", arguments: edits.indices)
    func editsOneThing(index: Int) throws {
        let own = Self.edits[index]
        let bench = try bench(own.at)
        let before = try bench.snapshot()
        let (untouched, _) = try open(CommandID(own.command), in: bench)
        untouched.confirm()
        #expect(bench.window.dialog == nil)
        #expect(Bench.changes(before, try bench.snapshot()).isEmpty, "손대지 않았는데 바뀌었다")

        try bench.pick(.caret(own.at))
        let (dialog, hand) = try open(CommandID(own.command), in: bench)
        #expect(hand.shown(own.field) == own.before)
        try hand.set(own.field, own.input)
        dialog.confirm()
        #expect(bench.window.dialog == nil)
        try bench.pick(.caret(own.at))
        let after = try bench.snapshot()
        if own.after != .null { #expect(after[own.path] == own.after) }
        let changed = Bench.changes(before, after)
        #expect(changed.contains(own.path) && changed.allSatisfy { ([own.path] + own.along).contains($0) }, "\(own.field): \(changed)")
        #expect(bench.session.undo())
        try bench.pick(.caret(own.at))
        #expect(Bench.changes(before, try bench.snapshot()).isEmpty)
    }

    @Test("링크의 주소와 글과 갈래를 함께 고쳐도 되돌리기 한 번이다")
    func editsLinkAtOnce() throws {
        let bench = try bench(Self.link)
        // 링크 안에서 하이퍼링크를 부르면 고치는 대화상자가 열린다.
        let (dialog, hand) = try open("insert.hyperlink", in: bench)
        try hand.set("연결할 곳", "이 문서의 책갈피")
        try hand.set("책갈피", "효과")
        try hand.set("보일 글", "기대 효과로")
        dialog.confirm()
        let own = try field("hyperlink", bench)
        #expect(own.link == "bookmark" && own.target == "효과" && own.text == "기대 효과로")
        #expect(bench.session.undo())
        let back = try field("hyperlink", bench)
        #expect(back.link == "web" && back.target == "https://www.korea.kr" && back.text == "Mac")
    }

    @Test("셀의 필드 이름: 하나만 바뀌고, 이름이 서로 다른 칸들은 빈칸으로 보인다")
    func cellNames() throws {
        let bench = try Bench.report(.cells("r2c1"))
        func edit(_ cells: String, shows: String, _ name: String?) throws {
            try bench.pick(.cells(cells))
            bench.window.perform("table.properties")
            let dialog = try #require(bench.window.dialog)
            dialog.view.select(1)
            let hand = Hand(view: dialog.view)
            #expect(hand.shown("필드 이름") == shows, "\(cells)")
            if let name { try hand.set("필드 이름", name) }
            dialog.confirm()
            #expect(bench.window.dialog == nil)
        }
        func names() -> [String] { bench.session.fields.map(\.name) }
        let before = try bench.snapshot()
        try edit("r2c1", shows: "", "단계")
        let changed = Bench.changes(before, try bench.snapshot())
        #expect(changed.allSatisfy { ["cell.format.name", "필드"].contains($0) || $0.hasPrefix("field.format") }, "\(changed)")
        #expect(names() == ["단계"])
        try edit("r2c2", shows: "", "상태")
        try edit("r2c1:r2c2", shows: "", nil)
        #expect(names() == ["단계", "상태"], "섞인 이름을 손대지 않으면 저마다 그대로다")
        try edit("r2c1:r2c2", shows: "", "같은 이름")
        #expect(names() == ["같은 이름", "같은 이름"])
        #expect(bench.session.undo() && names() == ["단계", "상태"])
    }

    // MARK: 메뉴

    @Test("맥락 메뉴와 메뉴는 커서가 든 필드에 할 수 있는 것만 켠다", arguments: [
        (link, ["field.link.open", "field.link.edit", "field.link.remove"]), (click, ["field.click-here.edit", "field.click-here.remove"]), (mark, ["field.bookmark.edit", "field.bookmark.remove"]), ("s1/p3@0", []),
    ])
    func menus(at: String, expected: [String]) throws {
        let bench = try bench(at)
        let all = CommandTable.all.filter { $0.id.name.hasPrefix("field.") }
        #expect(all.filter { $0.unavailable(in: bench.window.state) == nil }.map(\.id.name) == expected)
        let shown = ContextMenu.commands(bench.window.state).flatMap { $0 }.map(\.name).filter { $0.hasPrefix("field.") }
        #expect(shown == expected)
    }

    @Test("없애면 글은 남는다", arguments: [(link, "field.link.remove", "Mac"), (mark, "field.bookmark.remove", "고쳐서"), (click, "field.click-here.remove", "만들고 시험한다")])
    func remove(at: String, command: String, text: String) throws {
        let bench = try bench(at)
        let count = bench.session.fields.count
        bench.window.perform(CommandID(command))
        #expect(bench.session.fields.count == count - 1)
        #expect(bench.session.paragraphs.contains { $0.text.contains(text) })
        #expect(!bench.session.paragraphs.contains { $0.text.contains("담당자의 이름") } || at != Self.click)
        #expect(bench.session.undo() && bench.session.fields.count == count)
    }

    // MARK: 링크 열기

    /// 창을 띄우거나 앱을 열지 않고, 무엇을 묻고 열었는지만 적는다.
    private func watching(_ answer: Bool = false, _ work: () throws -> Void) rethrows -> (asked: [String], opened: [String], shown: [String]) {
        let (confirm, launch, show) = (LinkTarget.confirm, LinkTarget.launch, LinkTarget.show)
        defer { (LinkTarget.confirm, LinkTarget.launch, LinkTarget.show) = (confirm, launch, show) }
        var out: (asked: [String], opened: [String], shown: [String]) = ([], [], [])
        LinkTarget.confirm = { out.asked.append($0); return answer }
        LinkTarget.launch = { out.opened.append($0.absoluteString) }
        LinkTarget.show = { out.shown.append($0.path) }
        try work()
        return out
    }

    @Test("⌘을 누른 채 링크를 누르면 열리고, 그냥 누르거나 옆을 누르면 열리지 않는다")
    func commandClick() throws {
        let bench = try bench()
        let area = try #require(bench.session.areas(from: "s1/p5@7", to: "s1/p5@10").first).rect
        func press(_ x: CGFloat, _ modifiers: NSEvent.ModifierFlags) throws {
            let place = bench.page.viewRect(PagePlace(page: 0, rect: CGRect(x: x, y: area.midY, width: 0, height: 0))).origin
            let event = try #require(NSEvent.mouseEvent(
                with: .leftMouseDown, location: bench.page.convert(place, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            bench.page.mouseDown(with: event)
        }
        #expect(try watching { try press(area.midX, []) }.opened.isEmpty)
        #expect(try watching { try press(area.maxX + 1, .command) }.opened.isEmpty)
        let own = try watching { try press(area.midX, .command) }
        #expect(own.opened == ["https://www.korea.kr"] && own.asked.isEmpty)
        #expect(watching { bench.window.perform("field.link.open") }.opened == ["https://www.korea.kr"])
    }

    @Test("웹과 전자우편만 바로 열고, 나머지는 묻거나 열지 않는다")
    func untrustedTargets() throws {
        let folder = try temporaryFolder().resolvingSymlinksInPath()
        for name in ["표.hwpx", "실행.command", "메모.txt"] { try Data("x".utf8).write(to: folder.appending(path: name)) }
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: folder.appending(path: "실행.command").path)
        func read(_ link: String, _ target: String) throws -> LinkTarget {
            let json = ["kind": "hyperlink", "name": "", "at": "s1/p1@0", "text": "", "link": link, "target": target]
            return LinkTarget(try JSONDecoder().decode(FieldEntry.self, from: JSONEncoder().encode(json)), folder: folder)
        }
        func isOpen(_ own: LinkTarget) -> Bool { if case .open = own { true } else { false } }
        func isAsk(_ own: LinkTarget) -> Bool { if case .ask = own { true } else { false } }
        func isShown(_ own: LinkTarget) -> Bool { if case .reveal = own { true } else { false } }
        func isRefused(_ own: LinkTarget) -> Bool { if case .refuse = own { true } else { false } }
        for (link, target) in [("web", "https://www.korea.kr/a?b=1"), ("web", "HTTP://example.com"), ("web", "mailto:a@example.com"), ("mail", "a@example.com"), ("file", "https://example.com/a.hwp")] { #expect(isOpen(try read(link, target)), "\(target)") }
        for (link, target) in [
            ("web", "www.example.com"), ("web", "www.example.com:8080"), ("web", "javascript:alert(1)"), ("web", "ssh://example.com"), ("web", "x-apple.systempreferences:"), ("web", "smb://example.com/a"), ("file", "표.hwpx"), ("file", folder.path + "/메모.txt"),
            ("web", folder.appending(path: "메모.txt").absoluteString),
        ] { #expect(isAsk(try read(link, target)), "\(target)") }
        for (link, target) in [("file", "실행.command"), ("file", "/System/Applications/Calculator.app"), ("file", "/bin/ls"), ("web", "file:///bin/ls"), ("web", "file://server/bin/ls?a.txt")] { #expect(isShown(try read(link, target)), "\(target)") }
        for (link, target) in [("file", "없는 것.hwp"), ("file", "C:\\자료\\표.hwp"), ("web", "C:\\자료\\표.hwp"), ("file", "")] { #expect(isRefused(try read(link, target)), "\(target)") }
        #expect(try read("bookmark", "효과") == .bookmark("효과"))
        let odd = try #require(URL(filePath: "/tmp/a\u{202E}xcod.hwp") as URL?)
        #expect(LinkTarget.shown(odd) == "/tmp/a\\u{202e}xcod.hwp", "글의 방향을 뒤집는 글자를 드러낸다")
    }

    @Test("앱이나 스크립트나 꾸러미일 수 있는 것은 열지 않고 있는 곳만 보인다")
    func unsafeFiles() throws {
        let folder = try temporaryFolder().resolvingSymlinksInPath()
        let files = FileManager.default
        func made(_ name: String, isFolder: Bool = false) throws -> URL {
            let url = folder.appending(path: name)
            if isFolder { try files.createDirectory(at: url, withIntermediateDirectories: false) } else { try Data("x".utf8).write(to: url) }
            return url
        }
        var unsafe = try ["설치.pkg", "설치.mpkg", "동작.action", "a.jar", "a.command", "a.terminal", "a.webloc", "a.inetloc", "a.fileloc", "a.dmg", "a.mobileconfig", "a.scpt", "a.html", "a.svg", "a.docm", "이름만", "a.pdf.app"].map { try made($0) }
        unsafe += try ["흐름.workflow", "번들.pkg", "폴더", "표.pdf", "묶음.app"].map { try made($0, isFolder: true) }
        let running = try made("실행.txt")
        try files.setAttributes([.posixPermissions: 0o755], ofItemAtPath: running.path)
        unsafe.append(running)
        // 심볼릭 링크와 가명은 이름이 문서여도 다른 것을 연다.
        let link = folder.appending(path: "링크.hwpx")
        try files.createSymbolicLink(at: link, withDestinationURL: folder.appending(path: "a.command"))
        unsafe.append(link)
        let alias = folder.appending(path: "가명.pdf")
        try URL.writeBookmarkData(try folder.appending(path: "a.command").bookmarkData(options: .suitableForBookmarkFile), to: alias)
        unsafe.append(alias)
        let dangling = folder.appending(path: "끊긴.hwpx")
        try files.createSymbolicLink(at: dangling, withDestinationURL: folder.appending(path: "없다.hwpx"))
        unsafe.append(dangling)
        let bench = try bench()
        func open(_ url: URL) throws -> (asked: [String], opened: [String], shown: [String]) {
            try bench.session.run([EngineOperation("field.format", ["field": ["at": .string(Self.link)], "set": ["kind": "file", "target": .string(url.path)]])])
            try bench.pick(.caret(Self.link))
            return watching(true) { bench.window.perform("field.link.open") }
        }
        for url in unsafe {
            let own = try open(url)
            #expect(own.asked.isEmpty && own.opened.isEmpty, "\(url.lastPathComponent)")
            #expect(own.shown.count == 1, "\(url.lastPathComponent)")
        }
        let safe = try ["표.HWPX", "a.hwp", "a.pdf", "a.png", "a.txt", "a.xlsx"].map { try made($0) }
        for url in safe {
            let own = try open(url)
            #expect(own.asked.count == 1 && own.opened.count == 1, "\(url.lastPathComponent)")
        }
        // 안전한 것을 가리키는 심볼릭 링크는 가리키는 것을 묻고 연다.
        let good = folder.appending(path: "좋은 링크")
        try files.createSymbolicLink(at: good, withDestinationURL: safe[2])
        #expect(try open(good).asked == [safe[2].path])
    }

    @Test("물었을 때 취소하면 열지 않는다")
    func asking() throws {
        let bench = try bench()
        try bench.session.run([EngineOperation("field.format", ["field": ["at": .string(Self.link)], "set": ["kind": "web", "target": "ssh://example.com"]])])
        try bench.pick(.caret(Self.link))
        let refused = watching { bench.window.perform("field.link.open") }
        #expect(refused.asked == ["ssh://example.com"] && refused.opened.isEmpty)
        #expect(watching(true) { bench.window.perform("field.link.open") }.opened == ["ssh://example.com"])
    }

    @Test("웹 주소에 빠진 https://를 붙이고, 있는 것은 그대로 둔다", arguments: [
        ("web", "www.korea.kr", "https://www.korea.kr"), ("web", " http://a.kr ", "http://a.kr"), ("web", "", ""), ("web", "mailto:a@b.kr", "mailto:a@b.kr"), ("mail", "mailto:a@b.kr", "a@b.kr"), ("file", "자료/표.hwpx", "자료/표.hwpx"), ("bookmark", "효과", "효과"),
    ])
    func completes(kind: String, typed: String, expected: String) { #expect(LinkTarget.completed(typed, kind: kind) == expected) }
}
