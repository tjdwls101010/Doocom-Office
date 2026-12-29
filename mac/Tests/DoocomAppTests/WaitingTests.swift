import AppKit
import PDFKit
import Testing
@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 오래 걸리는 일. 하는 동안 창이 멈추지 않고, 얼마나 했는지 보이고, 그만둘 수 있다.
@MainActor
@Suite(.serialized)
struct WaitingTests {
    /// 쪽마다 글이 가득한 `count`쪽
    private func open(_ count: Int) throws -> Bench {
        let session = try EngineSession(newDocument: "hwpx")
        let line = String(repeating: "글이 가득한 쪽을 만든다. ", count: 60)
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string((1...count).map { "\($0)째 쪽. \(line)" }.joined(separator: "\n"))])])
        try session.run((2...count).map { EngineOperation("page.break", ["at": .string("s1/p\($0)")]) })
        let bench = Bench(session)
        bench.resize(CGSize(width: 1240, height: 760))
        return bench
    }

    private func wait(_ limit: TimeInterval = 20, until isDone: () -> Bool) {
        let end = Date(timeIntervalSinceNow: limit)
        while !isDone(), Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.005)) }
    }

    private func act(_ bench: Bench) -> ToolButton? { bench.window.workspace.status.act }
    private func said(_ bench: Bench) -> String { bench.window.workspace.status.message?.text ?? "" }

    @Test("PDF를 만드는 동안 주 스레드가 돌고 진행이 보이며, 그사이 고친 글은 들어가지 않는다. 끝나면 Finder에서 볼 수 있다")
    func pdf() throws {
        let bench = try open(300)
        let url = try temporaryFolder().appending(path: "보고서.pdf")
        let (reveal, clock) = (StartView.reveal, ContinuousClock())
        defer { StartView.reveal = reveal }
        var shown: [String] = []
        StartView.reveal = { shown.append($0.lastPathComponent) }
        let start = clock.measure { bench.window.export("pdf", to: url) }
        #expect(bench.window.exporting != nil && act(bench)?.title == "중단")
        bench.page.insertText("나중에 친 글", replacementRange: NSRange(location: NSNotFound, length: 0))
        bench.window.refreshNow()
        // 다른 내보내기를 겹쳐 시작하지 않는다.
        bench.window.export("pdf", to: url)
        #expect(said(bench).contains("진행 중인 내보내기가 끝난 후"))
        // 한 번 늦은 것은 이 Mac이 바빠 차례를 늦게 받은 것일 수 있다. 주 스레드가 일을 하고 있었다면 만드는 동안의 대부분을 멈춘다.
        var (sawProgress, stalled) = (false, Duration.zero)
        let began = clock.now
        wait {
            var fraction: Double?
            let turn = clock.measure { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.001)) }
            if turn > .milliseconds(100) { stalled += turn }
            fraction = bench.window.workspace.status.fraction
            if let fraction, fraction > 0, fraction < 1 { sawProgress = true }
            return bench.window.exporting == nil
        }
        // 시작하는 데 걸린 시간도 만드는 시간에 견준다. 밀리초로 정해 두면 느린 기계에서 우리 탓 없이 진다. 주 스레드에서 만들었다면 둘이 거의 같다.
        let whole = clock.now - began
        #expect(sawProgress && stalled < whole / 4 && start < whole / 4, "\(start), \(stalled) / \(whole)")
        #expect(said(bench) == "“보고서.pdf”로 내보냈습니다" && act(bench)?.title == "Finder에서 보기")
        act(bench)?.press()
        #expect(shown == ["보고서.pdf"])
        let document = try #require(PDFDocument(url: url))
        #expect(document.pageCount == 300 && document.page(at: 0)?.string?.contains("나중에 친 글") == false)
    }

    @Test("멈추면 PDF는 만들지 않고, PNG는 만든 만큼 두고 몇 개인지 말한다")
    func stopping() throws {
        let bench = try open(300)
        let folder = try temporaryFolder()
        let url = folder.appending(path: "보고서.pdf")
        bench.window.export("pdf", to: url)
        act(bench)?.press()
        wait { bench.window.exporting == nil }
        #expect(!FileManager.default.fileExists(atPath: url.path) && said(bench) == "내보내기를 중단했습니다. 생성된 파일이 없습니다" && act(bench) == nil)
        let export = ImageExport(session: bench.session, name: "그림")
        #expect(throws: ExportJob.Interrupted.self) { _ = try export.work(to: folder)({ done, _ in done < 2 }) }
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).count == 2)
    }

    @Test("만들다 실패하면 만든 수와 까닭을 말하고, 주 스레드 밖에서도 결과가 온다")
    func failing() throws {
        let job = ExportJob()
        var ends: [String] = []
        func told(_ end: ExportJob.End) { switch end { case .done(let count): ends.append("done \(count)"); case .stopped(let count): ends.append("stopped \(count)"); case .failed(let why, let made): ends.append("failed \(made) \(why)") } }
        job.run({ _ in throw ExportJob.Interrupted(made: 8, reason: "디스크가 가득 찼습니다") }, finish: told)
        wait { ends.count == 1 }
        job.run({ _ in throw EngineError(reason: "쓸 수 없다") }, finish: told)
        wait { ends.count == 2 }
        #expect(ends == ["failed 8 디스크가 가득 찼습니다", "failed 0 쓸 수 없습니다"] && ExportJob.running == 0)
        // 좁은 창에서도 단추와 막대가 확대 도구를 덮지 않는다.
        let bench = Bench(try Report.make())
        for width in [CGFloat(640), 1240] {
            bench.resize(CGSize(width: width, height: 760))
            let status = bench.window.workspace.status
            status.say("PDF로 내보내는 중: 123/609쪽", act: ("중단", {}), stays: true, fraction: 0.2)
            status.layoutSubtreeIfNeeded()
            let frame = try #require(status.act).frame
            #expect(frame.minX > 0 && frame.maxX <= status.fontsPlace.minX, "\(frame)")
        }
    }
}
