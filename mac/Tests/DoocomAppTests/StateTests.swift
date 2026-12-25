import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 칠 때마다 읽는 상태. 기억해 두는 것이 있어도 문서가 어떻게 바뀌든 지금 문서의 것이어야 한다.
@MainActor
struct StateTests {
    private func read(_ session: EngineSession) -> DocumentState { DocumentState(reading: session, view: ViewOptions(), width: 1240, zoom: 1) }

    @Test("스타일을 만들고 고치고 지우고 되돌리고 다시 해도 지금 문서의 목록이다")
    func styles() throws {
        let bench = try Bench.report()
        func names() -> [String] { read(bench.session).styles.map(\.name) }
        func size() -> String? { read(bench.session).styles.first { $0.name == "새것" }?.size }
        let first = names()
        try bench.session.run([EngineOperation("style.create", ["name": "새것", "like": "s1/p3@0"])])
        #expect(names() == first + ["새것"] && size() == "10pt")
        try bench.session.run([EngineOperation("style.edit", ["style": "새것", "like": "s1/p1@0"])])
        #expect(size() == "20pt")
        #expect(bench.session.undo() && size() == "10pt")
        #expect(bench.session.undo() && names() == first)
        #expect(bench.session.redo() && names() == first + ["새것"])
        try bench.session.run([EngineOperation("style.delete", ["style": "새것"])])
        #expect(names() == first)
        // 다른 문서의 것과 섞이지 않는다.
        let other = try EngineSession(opening: fixture("typing.hwpx"))
        #expect(read(other).styles.map(\.name) != first || read(other).styles.isEmpty)
        #expect(names() == first)
    }

    @Test("누름틀을 채우고 비우고 되돌리면 커서가 있는 필드의 글도 따라 바뀌고, 다른 이름으로 저장해도 같다")
    func field() throws {
        let bench = try Bench.report(.caret("s1/p5@0"))
        try bench.session.run([EngineOperation("field.click_here", ["at": "s1/p5@0", "guide": "이름 쓰기", "name": "성명"])])
        let at = try #require(bench.session.fields.first { $0.name == "성명" }?.at)
        func here() throws -> FieldEntry? { try bench.session.select(from: at, to: at); return read(bench.session).field }
        #expect(try here()?.kind == "click_here" && here()?.text == "" && here()?.at == at)
        try bench.session.run([EngineOperation("field.fill", ["field": ["name": "성명"], "text": "홍길동"])])
        #expect(try here()?.text == "홍길동")
        let url = try temporaryFolder().appending(path: "다른 이름.hwpx")
        #expect(try bench.session.save(to: url) == .saved)
        #expect(try here()?.text == "홍길동" && read(bench.session).engine.modified == false)
        #expect(bench.session.undo())
        #expect(try here()?.text == "")
        #expect(bench.session.redo())
        #expect(try here()?.text == "홍길동")
        // 필드 밖에는 없다.
        try bench.session.select(from: "s1/p1@0", to: "s1/p1@0")
        #expect(read(bench.session).field == nil)
    }

    @Test("개체에 건 링크도 개체를 고르면 안다")
    func objectLink() throws {
        let bench = try Bench.report()
        try FieldTests.addFields(to: bench.session)
        for entry in bench.session.fields where entry.kind != "cell" {
            try bench.session.select(from: entry.at, to: entry.at)
            #expect(read(bench.session).field == entry, "\(entry.at)")
        }
    }
}
