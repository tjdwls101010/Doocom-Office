import Foundation
import Testing

@testable import DoocomApp

/// 최근 문서의 목록. 이 Mac의 설정이 아니라 임시로 만든 곳에 적는다.
@MainActor
struct RecentsTests {
    private let name = "recents-\(UUID().uuidString)"
    private var store: UserDefaults { UserDefaults(suiteName: name)! }
    private func end() { UserDefaults.standard.removePersistentDomain(forName: name) }

    private func file(_ name: String, in folder: URL) throws -> URL {
        let own = folder.appending(path: name)
        try Data("x".utf8).write(to: own)
        return own
    }
    private func names(_ files: [URL]) -> [String] { files.map { $0.lastPathComponent.precomposedStringWithCanonicalMapping } }

    @Test("새것이 앞이고 같은 것은 한 번이며, 정한 수까지만 적는다. 앱을 다시 켜도 그대로다")
    func order() throws {
        defer { end() }
        let folder = try temporaryFolder()
        let own = Recents(store: store) { 3 }
        for name in ["가.hwp", "나.hwp", "다.hwp", "라.hwp"] { own.note(try file(name, in: folder)) }
        own.note(folder.appending(path: "다.hwp".decomposedStringWithCanonicalMapping))
        #expect(names(own.files) == ["다.hwp", "라.hwp", "나.hwp"])
        #expect(names(Recents(store: store).files) == ["다.hwp", "라.hwp", "나.hwp"])
        own.forget([folder.appending(path: "라.hwp")])
        #expect(names(Recents(store: store).files) == ["다.hwp", "나.hwp"])
        own.clear()
        #expect(Recents(store: store).files.isEmpty)
        let none = Recents(store: store) { 0 }
        none.note(try file("마.hwp", in: folder))
        #expect(none.files.isEmpty, "시스템에서 최근 항목을 두지 않기로 했다")
    }

    @Test("옮기거나 이름을 바꾼 것을 따라가고, 지운 것은 있던 자리로 남는다. 옮긴 것을 새 자리에서 또 열면 한 번만 있다")
    func moving() throws {
        defer { end() }
        let folder = try temporaryFolder()
        let all = try ["가.hwp", "나.hwp", "다.hwp"].map { try file($0, in: folder) }
        let own = Recents(store: store)
        all.reversed().forEach(own.note)
        let moved = folder.appending(path: "안/새 이름.hwp")
        try FileManager.default.createDirectory(at: moved.deletingLastPathComponent(), withIntermediateDirectories: true)
        try FileManager.default.moveItem(at: all[0], to: moved)
        try FileManager.default.removeItem(at: all[1])
        #expect(names([own.find(all[0]), own.find(all[1])]) == ["새 이름.hwp", "나.hwp"])
        #expect(names(own.find()) == ["새 이름.hwp", "나.hwp", "다.hwp"] && names(Recents(store: store).files) == ["새 이름.hwp", "나.hwp", "다.hwp"])
        // 그 자리에 다른 문서가 오면 그것이다.
        _ = try file("나.hwp", in: folder)
        #expect(names(own.find())[1] == "나.hwp")
        let again = folder.appending(path: "또 옮김.hwp")
        try FileManager.default.moveItem(at: moved, to: again)
        own.note(again)
        #expect(names(own.find()) == ["또 옮김.hwp", "나.hwp", "다.hwp"])
    }

    @Test("적은 것이 깨졌거나 다른 꼴이어도 켜진다")
    func broken() throws {
        defer { end() }
        for value in [["path"], [["path": 3], ["mark": Data()], ["path": "/가.hwp", "mark": Data("엉터리".utf8)]], "글"] as [Any] {
            store.set(value, forKey: "recentDocuments")
            let own = Recents(store: store)
            own.find()
            #expect(own.files.allSatisfy { $0.path == "/가.hwp" })
        }
    }
}
