import AppKit
import DoocomKit
import PDFKit
import Testing

@testable import DoocomApp

/// 인쇄와 내보내기의 결과를 파일로 받아 다시 읽는다. 기대하는 글은 시험이 문서에 넣은 것이다.
@MainActor
@Suite(.serialized)
struct PrintingTests {
    let session: EngineSession
    let work: URL
    private static let words = ["첫째", "둘째", "셋째", "넷째", "다섯째"]

    /// 쪽마다 낱말 하나씩인 다섯 쪽. 마지막 쪽은 가로다.
    init() throws {
        work = try temporaryFolder()
        session = try EngineSession(opening: fixture("typing.hwpx"))
        try session.run([EngineOperation("text.delete", ["from": "s1/p1@0", "to": "s1/p6"])])
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string(Self.words.map { "\($0) 쪽" }.joined(separator: "\n"))])])
        for number in 2...4 { try session.run([EngineOperation("page.break", ["at": .string("s1/p\(number)")])]) }
        try session.run([EngineOperation("section.split", ["at": "s1/p5"])])
        try session.run([EngineOperation("page.setup", ["at": "s2/p1", "set": ["landscape": true]])])
        try #require(session.pageCount == 5)
        try #require(session.pageSize(4).width > session.pageSize(4).height)
    }

    private func pages(_ url: URL) throws -> [String] {
        let document = try #require(PDFDocument(url: url))
        return (0..<document.pageCount).map { document.page(at: $0)?.string ?? "" }
    }

    /// 인쇄 창 없이, 창에서 고를 것을 `choose`로 정하고 PDF로 인쇄한다.
    private func printed(_ choose: (NSPrintInfo) -> Void) throws -> URL {
        let url = work.appending(path: "\(UUID().uuidString).pdf")
        let operation = PrintView.operation(for: session, title: "시험")
        (operation.showsPrintPanel, operation.showsProgressPanel) = (false, false)
        operation.printInfo.jobDisposition = .save
        operation.printInfo.dictionary()[NSPrintInfo.AttributeKey.jobSavingURL] = url
        choose(operation.printInfo)
        try #require(operation.run())
        return url
    }

    @Test("모두 인쇄하면 쪽마다 한 장이고, 가로 쪽은 돌려서 잘리지 않게 놓는다")
    func whole() throws {
        let url = try printed { _ in }
        let own = try pages(url)
        #expect(own.count == 5 && zip(own, Self.words).allSatisfy { $0.contains($1) }, "\(own)")
        let document = try #require(PDFDocument(url: url))
        for (index, word) in Self.words.enumerated() {
            let page = try #require(document.page(at: index))
            let paper = page.bounds(for: .mediaBox)
            #expect(abs(paper.width - 595.28) < 1 && abs(paper.height - 841.86) < 1)
            let text = try #require(document.findString(word, withOptions: []).first).bounds(for: page)
            #expect(paper.contains(text) && (text.height > text.width) == (index == 4), "\(word): \(text)")
        }
    }

    /// A4는 595×842pt, A5는 420×595pt다. 기대하는 자리는 손으로 구했다.
    @Test("고른 종이가 문서의 용지와 달라도 줄이거나 돌려서 한 장에 담는다")
    func placing() {
        let (a4, a5) = (CGSize(width: 595, height: 842), CGSize(width: 420, height: 595))
        func corners(_ page: CGSize, _ paper: CGSize) -> CGRect { CGRect(origin: .zero, size: page).applying(PrintView.placing(page, on: paper)) }
        #expect(corners(a4, a4) == CGRect(origin: .zero, size: a4))
        #expect(corners(a5, a4) == CGRect(x: 87.5, y: 123.5, width: 420, height: 595), "작은 쪽은 키우지 않는다")
        let small = corners(a4, a5)
        #expect(small.width < 420.1 && small.height < 595.1 && small.minX > -0.1 && small.minY > -0.1 && small.width > 415)
        #expect(corners(CGSize(width: 842, height: 595), a4) == CGRect(origin: .zero, size: a4))
        // 가로 쪽의 왼쪽 위는 세로 종이의 오른쪽 위로 간다.
        #expect(CGPoint.zero.applying(PrintView.placing(CGSize(width: 842, height: 595), on: a4)) == CGPoint(x: 595, y: 0))
    }

    @Test("이 사람의 프린터 설정에서 시작하고, 종이의 크기와 방향과 배율을 인쇄 창에서 고른다")
    func startsFromTheUsualSettings() throws {
        let usual = NSPrintInfo()
        usual.dictionary()[NSPrintInfo.AttributeKey.copies] = 3
        (usual.scalingFactor, usual.paperSize, usual.topMargin) = (0.5, CGSize(width: 420, height: 595), 90)
        let operation = PrintView.operation(for: session, title: "시험", usual: usual)
        #expect(operation.printInfo.dictionary()[NSPrintInfo.AttributeKey.copies] as? Int == 3)
        // 종이와 여백과 배율은 문서의 것이고, 쓰던 설정은 그대로 남는다.
        #expect(operation.printInfo.scalingFactor == 1 && operation.printInfo.topMargin == 0 && abs(operation.printInfo.paperSize.width - 595.28) < 1)
        #expect(usual.scalingFactor == 0.5 && usual.topMargin == 90)
        #expect(operation.printPanel.options.isSuperset(of: [.showsPaperSize, .showsOrientation, .showsScaling, .showsCopies, .showsPageRange, .showsPreview]))
    }

    @Test("인쇄 창에서 고른 쪽만 인쇄한다")
    func range() throws {
        let url = try printed {
            $0.dictionary()[NSPrintInfo.AttributeKey.allPages] = false
            $0.dictionary()[NSPrintInfo.AttributeKey.firstPage] = 2
            $0.dictionary()[NSPrintInfo.AttributeKey.lastPage] = 3
        }
        let own = try pages(url)
        #expect(own.count == 2 && own[0].contains("둘째") && own[1].contains("셋째"), "\(own)")
    }

    @Test("PDF의 쪽수와 크기와 글자가 화면과 같고, 찾을 수 있고, 제목이 있다")
    func pdf() throws {
        try session.run([EngineOperation("document.information", ["set": ["title": "사업 계획", "author": "두컴"]])])
        let url = work.appending(path: "내보낸 것.pdf")
        try session.exportPDF(to: url)
        let document = try #require(PDFDocument(url: url))
        #expect(document.pageCount == session.pageCount)
        for index in 0..<5 {
            let page = try #require(document.page(at: index))
            #expect(page.string?.trimmingCharacters(in: .whitespacesAndNewlines) == "\(Self.words[index]) 쪽")
            let (size, own) = (page.bounds(for: .mediaBox).size, session.pageSize(index))
            #expect(abs(size.width - own.width) < 0.01 && abs(size.height - own.height) < 0.01)
        }
        let found = document.findString("셋째", withOptions: [])
        #expect(found.count == 1 && found.first?.pages.first.map(document.index(for:)) == 2)
        // 고른 글자의 자리가 화면이 말하는 자리와 같다. PDF는 아래에서 위로 센다.
        let place = try #require(session.areas(from: "s1/p3@0", to: "s1/p3@2").first)
        let picked = try #require(found.first).bounds(for: try #require(document.page(at: 2)))
        #expect(abs(picked.minX - place.rect.minX) < 2 && abs(picked.width - place.rect.width) < 4, "\(picked) ≠ \(place.rect)")
        #expect(document.documentAttributes?[PDFDocumentAttribute.titleAttribute] as? String == "사업 계획")
        #expect(document.documentAttributes?[PDFDocumentAttribute.authorAttribute] as? String == "두컴")
    }

    @Test("제목이 없는 문서의 PDF에는 파일 이름이 제목으로 들어간다")
    func untitled() throws {
        let url = work.appending(path: "회의록(12월).hwpx")
        let session = try EngineSession(opening: fixture("typing.hwpx"))
        #expect(try session.save(to: url) == .saved)
        let pdf = work.appending(path: "a.pdf")
        try session.exportPDF(to: pdf)
        #expect(PDFDocument(url: pdf)?.documentAttributes?[PDFDocumentAttribute.titleAttribute] as? String == "회의록(12월)")
    }

    @Test("고른 쪽만 정한 해상도의 PNG로 내보내고, 있는 파일은 덮지 않는다")
    func images() async throws {
        let export = ImageExport(session: session, name: "보고서")
        #expect(Screen.faults(in: export.options).isEmpty)
        try Screen.shoot(export.options, "앱-그림 내보내기")
        #expect(export.resolution.selectedTag() == 150)
        export.range.stringValue = "5, 1-2"
        export.resolution.selectItem(withTag: 300)
        var steps: [Int] = []
        #expect(try await export.write(to: work) { done, _ in steps.append(done) } == 3)
        #expect(steps == [1, 2, 3])
        // 595.28pt × 300 / 72 = 2480.3. 마지막 쪽은 가로다.
        for (name, width) in [("보고서-001.png", 2481), ("보고서-002.png", 2481), ("보고서-005.png", 3508)] {
            let image = try #require(NSBitmapImageRep(data: Data(contentsOf: work.appending(path: name))))
            #expect(image.pixelsWide == width, "\(name) \(image.pixelsWide)")
        }
        export.range.stringValue = "2-3"
        #expect(throws: ImageExport.Problem.self) { try export.files(in: work) }
        #expect(!FileManager.default.fileExists(atPath: work.appending(path: "보고서-003.png").path))
    }

    @Test("인쇄한 것과 내보낸 PDF와 PNG는 같은 쪽이고, 채우지 않은 누름틀의 안내문이 없다")
    func guides() async throws {
        let guide = String(repeating: "여기에 담당 부서의 이름과 연락처를 빠짐없이 적으세요. ", count: 120)
        try session.run([EngineOperation("field.click_here", ["at": "s1/p1", "guide": .string(guide), "name": "담당"])])
        try #require(session.pageCount > 5, "안내문이 화면에서 쪽을 늘려야 한다")
        let exported = work.appending(path: "내보낸 것.pdf")
        try session.exportPDF(to: exported)
        let expected = try pages(exported)
        #expect(expected.count == 5 && !expected.contains { $0.contains("연락처") })
        let own = try pages(try printed { _ in })
        #expect(own.count == 5 && !own.contains { $0.contains("연락처") }, "\(own.count)쪽")
        #expect(zip(own, Self.words).allSatisfy { $0.contains($1) })
        #expect(try await ImageExport(session: session, name: "그림").write(to: work) { _, _ in } == 5)
        #expect(session.pageCount > 5, "화면은 그대로다")
    }

    /// Finder는 디스크 이름의 `:`을 `/`로 보인다.
    @Test("이름에 /가 보이는 문서도 PNG로 내보낸다")
    func slashInName() async throws {
        let export = ImageExport(session: session, name: "2026/12/25")
        export.range.stringValue = "1"
        #expect(try await export.write(to: work) { _, _ in } == 1)
        #expect(try FileManager.default.contentsOfDirectory(atPath: work.path) == ["2026:12:25-001.png"])
    }

    @Test("쪽 범위를 읽고, 틀리면 까닭을 말한다")
    func ranges() throws {
        #expect(try ImageExport.pages("", count: 3) == [1, 2, 3])
        #expect(try ImageExport.pages("7, 1 - 3,2", count: 9) == [1, 2, 3, 7])
        for (wrong, reason) in [("3-1", "쪽 범위가 아닙니다"), ("가", "쪽 범위가 아닙니다"), ("-", "쪽 범위가 아닙니다"), ("8-12", "9쪽까지"), ("0", "9쪽까지")] {
            #expect { try ImageExport.pages(wrong, count: 9) } throws: { $0.localizedDescription.contains(reason) }
        }
    }
}
