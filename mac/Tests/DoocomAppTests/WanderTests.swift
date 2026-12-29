import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 사람이 하듯 잇달아 하는 조작. 씨앗이 같으면 차례도 같다.
///
/// 넓게 돌리려면 환경 변수를 준다: `DOOCOM_WANDER_DOCUMENTS`(문서들, 줄바꿈으로 나눈다), `DOOCOM_WANDER_SEEDS`(`1-50`), `DOOCOM_WANDER_STEPS`. 어긋나면 가장 짧은 차례로 줄여 보여 준다.
@MainActor
struct WanderTests {
    private nonisolated static let environment = ProcessInfo.processInfo.environment
    private nonisolated static let documents: [String] = environment["DOOCOM_WANDER_DOCUMENTS"]?.split(separator: "\n", omittingEmptySubsequences: false).map(String.init) ?? ["", Mixed.name, Mixed.long]
    private nonisolated static let seeds: [UInt64] = {
        let ends = (environment["DOOCOM_WANDER_SEEDS"] ?? "18-19").split(separator: "-").compactMap { UInt64($0) }
        return Array(ends[0]...(ends.last ?? ends[0]))
    }()
    private nonisolated static let count = environment["DOOCOM_WANDER_STEPS"].flatMap(Int.init) ?? 100

    @Test("아무렇게나 이어서 조작해도 글과 커서와 되돌리기가 어긋나지 않는다", arguments: documents, seeds)
    func wander(document: String, seed: UInt64) throws { try wander(document, seed) }

    @Test("두 쪽을 나란히 놓거나 한 쪽씩 넘겨 보며 해도 어긋나지 않는다", arguments: documents, [["view.pages.two"], ["view.pages.scroll"], ["view.pages.two", "view.pages.scroll"]])
    func wanderInRows(document: String, layout: [String]) throws { try wander(document, Self.seeds[0], layout) }

    private func wander(_ document: String, _ seed: UInt64, _ layout: [String] = []) throws {
        var random = Seeded(state: seed)
        let steps = (0..<Self.count).map { _ in Step.any(using: &random) }
        guard let fault = try Walker.walk(steps, in: document, layout) else { return }
        // 같은 까닭으로 어긋나는 가장 짧은 차례를 찾는다.
        var short = Array(steps.prefix(fault.at + 1))
        var size = short.count / 2
        let limit = Date(timeIntervalSinceNow: 60)
        while size > 0, Date() < limit {
            var from = 0
            while from < short.count, Date() < limit {
                var less = short
                less.removeSubrange(from..<min(from + size, less.count))
                if let own = try Walker.walk(less, in: document, layout), own.kind == fault.kind { short = Array(less.prefix(own.at + 1)) } else { from += size }
            }
            size /= 2
        }
        let last = try Walker.walk(short, in: document, layout) ?? fault
        Issue.record("씨앗 \(seed), \(URL(filePath: document).lastPathComponent)\n\(last.kind): \(last.detail)\n\(last.log.joined(separator: "\n"))")
    }
}

extension WanderTests {
    /// 글이 이어지는 묶음(본문, 칸, 각주, 글상자)마다의 첫 문단
    private static func starts(_ session: EngineSession) -> [String] {
        var seen: Set<Substring> = []
        return session.paragraphs.map(\.at).filter { at in seen.insert(at.prefix(upTo: at.lastIndex(of: "/") ?? at.endIndex)).inserted }
    }


    @Test("→로 간 길을 ←로 그대로 돌아온다", arguments: documents)
    func thereAndBack(document: String) throws {
        let session = try Mixed.open(document)
        var faults: [String] = []
        for start in Self.starts(session).prefix(150) {
            try session.select(from: "\(start)@0", to: "\(start)@0")
            if Walker.isOffScreen(start, in: session) { continue }
            var way = [(session.place!.to, session.caret)]
            for _ in 0..<300 {
                session.move(.right, extending: false)
                let now = (session.place!.to, session.caret)
                if now == way.last! { break }
                way.append(now)
                if session.caret.rect.height == 0 { faults.append("네모 없음 \(now.0)") }
            }
            for (at, before) in zip(way.dropLast(), way.dropFirst()).reversed() {
                session.move(.left, extending: false)
                // 보이지 않는 표시의 앞과 뒤는 같은 자리다.
                let (now, was) = (session.caretOffset, Int(at.0.split(separator: "@")[1]) ?? 0)
                let between = (session.paragraphWords as NSString).substring(with: NSRange(location: min(now, was), length: min(abs(now - was), session.paragraphWords.utf16.count - min(now, was))))
                if session.caret != at.1, !between.allSatisfy({ $0 == "\u{2060}" }) || session.place!.to.split(separator: "@")[0] != at.0.split(separator: "@")[0] { faults.append("\(at.0) → \(before.0) ← \(session.place!.to)"); break }
            }
        }
        #expect(faults.isEmpty, "\(faults.count)\n\(faults.prefix(12).joined(separator: "\n"))")
    }

    @Test("↓로 간 길을 ↑로 그대로 돌아온다", arguments: documents)
    func downAndUp(document: String) throws {
        let session = try Mixed.open(document)
        var faults: [String] = []
        for start in Self.starts(session).prefix(150) {
            for offset in [0, 7] {
                try session.select(from: "\(start)@\(offset)", to: "\(start)@\(offset)")
                if Walker.isOffScreen(start, in: session) { continue }
                var way = [(session.place!.to, session.caret)]
                for _ in 0..<40 {
                    session.move(.down, extending: false)
                    let now = (session.place!.to, session.caret)
                    // 더 갈 줄이 없으면 그 줄의 끝으로 간다.
                    if now.1.page == way.last!.1.page, now.1.rect.minY == way.last!.1.rect.minY, now.0.split(separator: "@")[0] == way.last!.0.split(separator: "@")[0] { break }
                    way.append(now)
                }
                try session.select(from: "\(start)@\(offset)", to: "\(start)@\(offset)")
                for _ in way.dropFirst() { session.move(.down, extending: false) }
                for (at, before) in zip(way.dropLast(), way.dropFirst()).reversed() {
                    session.move(.up, extending: false)
                    let (now, caret) = (session.place!.to, session.caret)
                    // 칸의 경계에 넘쳐 걸친 자리에서는 옆 칸으로 갈 수 있다. 줄은 같아야 한다.
                    let isSame = now.split(separator: "@")[0] == at.0.split(separator: "@")[0] ? caret == at.1 : caret.page == at.1.page && caret.rect.minY == at.1.rect.minY
                    // 표만 있는 줄의 표 옆이었으면 돌아올 때는 표 안으로 바로 들어간다.
                    if now.hasPrefix("\(at.0.split(separator: "@")[0])/t") { break }
                    if !isSame { faults.append("\(at.0) ↓ \(before.0) ↑ \(now)  \(at.1.rect) \(caret.rect)"); break }
                }
            }
        }
        #expect(faults.isEmpty, "\(faults.count)\n\(faults.prefix(12).joined(separator: "\n"))")
    }
}

/// 커서가 걸리기 쉬운 것을 모은 문서: 이모지, 자모로 적은 옛한글, 채운 누름틀과 빈 누름틀, 책갈피, 링크, 합친 칸, 글이 든 글상자, 표로 끝나는 본문
@MainActor
private enum Mixed {
    nonisolated static let name = "뒤섞은 문서"
    /// 구역 둘, 머리말과 꼬리말, 안쪽 표, 칸에 달린 각주, 쪽을 여럿 걸친 표, 빈 누름틀이 있는 문서
    nonisolated static let long = "긴 문서"
    static let guide = "이름을 쓰세요"

    /// 빈 이름이면 시험용 보고서다.
    static func open(_ document: String) throws -> EngineSession {
        guard document.isEmpty || document == name || document == long else { return try EngineSession(opening: URL(filePath: document)) }
        // 만든 일이 되돌리기 기록에 남지 않게 저장했다가 연다.
        let file = try temporaryFolder().appending(path: "a.hwpx")
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        _ = try (document.isEmpty ? Report.make() : document == name ? make() : makeLong()).save(to: file, allowingLoss: true)
        return try EngineSession(opening: file)
    }

    private static func makeLong() throws -> EngineSession {
        let session = try EngineSession(newDocument: "hwpx")
        func run(_ name: String, _ params: [String: JSONValue]) throws { try session.run([EngineOperation(name, params)]) }
        try run("text.insert", ["at": "s1/p1", "text": "첫 구역의 글이다\n바깥 표 앞\n\n이름: 입니다\n긴 표 앞\n\n둘째 구역의 글이다\n끝"])
        try run("field.click_here", ["at": "s1/p4@4", "guide": .string(guide), "name": "이름"])
        // 왼쪽 칸은 짧고 오른쪽 칸은 두 쪽을 넘는다.
        try run("table.create", ["at": "s1/p6", "rows": 3, "columns": 2, "text": [["짧은 칸", ""], ["아래 줄", "둘"], ["마지막", "셋"]]])
        try run("text.insert", ["at": "s1/p6/t1/r1c2/p1@0", "text": .string((1...130).map { "\($0)째 줄" }.joined(separator: "\n"))])
        try run("object.format", ["object": "s1/p6/t1", "set": ["as_character": false]])
        try run("table.create", ["at": "s1/p3", "rows": 2, "columns": 2, "text": [["바깥 하나", "바깥 둘"], ["바깥 셋", "바깥 넷"]]])
        try run("table.create", ["at": "s1/p3/t1/r1c1/p1", "rows": 2, "columns": 2, "text": [["안 하나", "안 둘"], ["안 셋", "안 넷"]]])
        try run("note.insert", ["at": "s1/p3/t1/r2c2/p1@2", "kind": "footnote", "text": "칸의 각주"])
        try run("page.header", ["at": "s1/p1", "text": "되풀이하는 머리말"])
        try run("page.footer", ["at": "s1/p1", "text": "{page}쪽"])
        try run("section.split", ["at": "s1/p7"])
        return session
    }

    private static func make() throws -> EngineSession {
        let session = try EngineSession(newDocument: "hwpx")
        func run(_ name: String, _ params: [String: JSONValue]) throws { try session.run([EngineOperation(name, params)]) }
        let lines = ["앞 😀👨\u{200D}👩\u{200D}👧 ᄒᆞᆫ글 e\u{301} 뒤", "이름: 입니다", "가운데 낱말에 책갈피와 링크가 있다. " + String(repeating: "이 문단은 여러 줄에 걸쳐 이어지도록 길게 썼다. ", count: 4), "", "", "상자 앞", "끝"]
        try run("text.insert", ["at": "s1/p1", "text": .string(lines.joined(separator: "\n"))])
        try run("field.click_here", ["at": "s1/p2@4", "guide": .string(guide), "name": "이름"])
        try run("field.bookmark", ["at": "s1/p3@5", "name": "가운데"])
        try run("field.hyperlink", ["from": "s1/p3@9", "to": "s1/p3@12", "kind": "web", "target": "https://example.com"])
        try run("shape.insert", ["at": "s1/p6@2", "kind": "text_box", "width": "60mm", "height": "20mm", "text": "상자 안의 글\n둘째 줄"])
        try run("table.create", ["at": "s1/p7@0", "rows": 4, "columns": 3, "text": [["가", "나", "다"], ["라", "마", "바"], ["사\n아", "자 😀", "차"], ["카", "타", "파"]]])
        try run("cell.merge", ["table": "s1/p7/t1", "cells": "r1c1:r2c1"])
        try run("cell.merge", ["table": "s1/p7/t1", "cells": "r3c2:r4c3"])
        return session
    }
}

/// 되풀이할 수 있는 난수(SplitMix64)
private struct Seeded: RandomNumberGenerator {
    var state: UInt64
    mutating func next() -> UInt64 {
        state &+= 0x9E37_79B9_7F4A_7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
        z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
        return z ^ (z >> 31)
    }
}

/// 조작 하나. 자리는 비율로 적어, 앞의 조작을 빼도 뜻이 남는다.
private enum Step {
    /// 자판의 키. 화살표와 지우기 같은 것
    case key(UInt16, String, NSEvent.ModifierFlags)
    /// 두벌식이 보내는 차례대로 넣기. `marked`면 조합 중인 글자를 표시로 준다.
    case hangul(String, marked: Bool)
    case text(String)
    /// 조합하다가 다른 일을 한다. `isEnded`면 입력기가 `unmarkText`로 끝낸다.
    case half(String, isEnded: Bool)
    /// 보이는 화면 안의 비율
    case click(CGPoint, count: Int, NSEvent.ModifierFlags)
    case drag(CGPoint, CGPoint)
    /// 글이 있는 곳에서 두 번이나 세 번 누른 채 다른 글까지 끈다. 0과 1 사이의 수로 보이는 쪽의 문단을 고른다.
    case dragUnits(Double, Double, clicks: Int)
    /// 보이는 쪽의 머리말이나 꼬리말 자리를 두 번 누른다.
    case enter(Double, footer: Bool)
    /// 표의 경계나 개체를 잡아 끈다.
    case grip(Double, CGSize)
    /// 개체를 눌러 고른다.
    case pick(Double)
    /// 문서의 다른 문단(표 칸, 머리말, 각주, 글상자)으로 간다.
    case go(Double, Double)
    /// 빈 누름틀 안에 섰다가 ⌥←→로 나온다.
    case throughGuide(forward: Bool)
    /// 모두 고르고, 붙이거나 친다.
    case replaceAll(paste: Bool)
    case zoom(CGFloat)
    case command(CommandID)

    static let words = ["안녕하세요", "한글", "값없이", "두컴", "의회", "닭"]
    static let texts = ["a", " ", "Hello, world", "12.5kg", "😀", "👨‍👩‍👧‍👦", "ᄒᆞᆫ글", "é", "“", "\u{1112}\u{119E}\u{11AB}"]
    static let arrows: [(UInt16, String)] = [(0x7B, "\u{F702}"), (0x7C, "\u{F703}"), (0x7D, "\u{F701}"), (0x7E, "\u{F700}")]
    static let commands: [CommandID] = ["edit.undo", "edit.undo", "edit.redo", "edit.cut", "edit.copy", "edit.copy", "edit.paste", "edit.paste", "edit.paste.text", "edit.select-all", "char.bold", "para.align.center", "edit.block", "edit.delete.word", "edit.delete.word-before", "edit.delete.line", "edit.delete.line-rest", "table.block", "table.insert.below", "table.delete.column", "cell.merge", "insert.footnote", "page.break.page"]

    /// 진짜 글쇠로 누를 명령들
    static let keys: [CommandID: (UInt16, String, NSEvent.ModifierFlags)] = [
        "edit.undo": (0x06, "z", .command), "edit.redo": (0x06, "z", [.command, .shift]), "edit.cut": (0x07, "x", .command), "edit.copy": (0x08, "c", .command), "edit.paste": (0x09, "v", .command), "edit.paste.text": (0x09, "v", [.command, .option, .shift]),
        "edit.select-all": (0x00, "a", .command), "edit.block": (0x63, "\u{F706}", .function), "edit.delete.line": (0x10, "y", .control), "edit.delete.line-rest": (0x10, "y", .option), "table.block": (0x60, "\u{F708}", .function), "page.break.page": (0x24, "\r", .control),
    ]

    static func any(using random: inout Seeded) -> Step {
        func spot() -> CGPoint { CGPoint(x: Double.random(in: 0...1, using: &random), y: Double.random(in: 0...1, using: &random)) }
        switch Int.random(in: 0..<100, using: &random) {
        case 0..<32:
            let (code, typed) = arrows.randomElement(using: &random)!
            let modifiers: [NSEvent.ModifierFlags] = [[], [], [], .shift, .shift, .option, [.option, .shift], .command, [.command, .shift]]
            return .key(code, typed, modifiers.randomElement(using: &random)!.union([.function, .numericPad]))
        case 32..<44: return .hangul(words.randomElement(using: &random)!, marked: Bool.random(using: &random))
        case 44..<50: return .text(texts.randomElement(using: &random)!)
        case 50..<52: return .half(["ㅎ", "하", "한"].randomElement(using: &random)!, isEnded: Bool.random(using: &random))
        case 52..<66:
            let keys: [(UInt16, String, NSEvent.ModifierFlags)] = [
                (0x24, "\r", []), (0x24, "\r", []), (0x24, "\r", .shift), (0x30, "\t", []), (0x30, "\t", []), (0x30, "\u{19}", .shift), (0x33, "\u{7F}", []), (0x33, "\u{7F}", []), (0x33, "\u{7F}", .option), (0x75, "\u{F728}", .function),
                (0x75, "\u{F728}", [.function, .option]), (0x35, "\u{1B}", []), (0x73, "\u{F729}", .function), (0x77, "\u{F72B}", .function), (0x74, "\u{F72C}", .function), (0x79, "\u{F72D}", .function), (0x79, "\u{F72D}", [.function, .shift]),
            ]
            let (code, typed, modifiers) = keys.randomElement(using: &random)!
            return .key(code, typed, modifiers)
        case 66..<72: return .click(spot(), count: 1, Int.random(in: 0..<4, using: &random) == 0 ? .shift : [])
        case 72..<75: return .click(spot(), count: Int.random(in: 2...3, using: &random), [])
        case 75..<76: return .drag(spot(), spot())
        case 76..<79: return .dragUnits(Double.random(in: 0..<1, using: &random), Double.random(in: 0..<1, using: &random), clicks: Int.random(in: 2...3, using: &random))
        case 79..<80: return .enter(Double.random(in: 0...1, using: &random), footer: Bool.random(using: &random))
        case 80..<81: return .grip(Double.random(in: 0..<1, using: &random), CGSize(width: Double.random(in: -30...30, using: &random), height: Double.random(in: -30...30, using: &random)))
        case 81..<82: return .pick(Double.random(in: 0..<1, using: &random))
        case 82..<85: return .go(Double.random(in: 0..<1, using: &random), Double.random(in: 0...1, using: &random))
        case 85..<87: return .throughGuide(forward: Bool.random(using: &random))
        case 87..<89: return .replaceAll(paste: Bool.random(using: &random))
        case 89..<90: return .zoom([0.5, 1, 1.25, 2].randomElement(using: &random)!)
        default: return .command(commands.randomElement(using: &random)!)
        }
    }
}

/// 어긋난 것 하나
private struct Fault: Error {
    let kind: String
    let detail: String
    var at = 0
    var log: [String] = []
}

/// 차례대로 조작하며 걸음마다 지켜야 할 것을 본다.
@MainActor
private final class Walker: PageViewDelegate {
    private let bench: Bench
    private var view: PageView { bench.page }
    private var session: EngineSession { bench.session }
    private let window: DocumentWindowController
    private var log: [String] = []
    private var refusals: [String] = []
    private var (isPlainCopy, isObjectCopy) = (false, false)

    static func walk(_ steps: [Step], in document: String, _ layout: [String] = []) throws -> Fault? {
        let own = try Walker(document, layout)
        let start = own.contents
        var index = 0
        do {
            for (at, step) in steps.enumerated() {
                index = at
                own.log.append("\(own.session.place.map { $0.from == $0.to ? $0.from : "\($0.from)~\($0.to)" } ?? "?") [\(own.session.context?.selected.kind.rawValue ?? "?")] \(step)")
                let before = own.session.place
                try own.take(step)
                try own.check(step, from: before)
            }
            index = steps.count - 1
            try own.rewind(to: start)
            return nil
        } catch var fault as Fault {
            (fault.at, fault.log) = (index, own.log)
            return fault
        }
    }

    private init(_ document: String, _ layout: [String]) throws {
        bench = Bench(try Mixed.open(document))
        window = bench.window
        bench.window.window?.setContentSize(CGSize(width: 1240, height: 900))
        bench.window.window?.contentView?.layoutSubtreeIfNeeded()
        for id in layout { window.perform(CommandID(id)) }
        view.board = FakeBoard()
        view.delegate = self
        view.refresh(contentChanged: true)
        window.refreshNow()
    }

    private var contents: [String] { session.paragraphs.map { "\($0.at) \($0.page ?? -1) \($0.text)" } }

    // MARK: 조작

    private func take(_ step: Step) throws {
        refusals = []
        let isPlain = [.caret, .text].contains(session.context?.selected.kind)
        switch step {
        case .key(let code, let typed, let modifiers):
            view.finishComposing()
            let row = session.caret
            let place = session.place
            press(code, typed, modifiers)
            // ⌥←→가 제자리면 ←→로도 더 갈 데가 없어야 한다.
            if [0x7B, 0x7C].contains(code), modifiers.contains(.option), !modifiers.contains(.shift), !view.isExtending, session.context?.selected.kind == .caret, let place, place == session.place {
                session.move(code == 0x7C ? .right : .left, extending: false)
                if session.place != place { throw Fault(kind: "⌥←→가 갇혔다", detail: place.to) }
            }
            // 줄의 처음과 끝은 같은 줄이다. 앞줄의 끝과 다음 줄의 처음은 글자 자리가 같아도 다른 곳이다.
            let isEdge = code == 0x73 || code == 0x77 || [0x7B, 0x7C].contains(code) && modifiers.contains(.command)
            if isEdge, isPlain, !Self.isOffScreen(session.place?.to ?? "", in: session), session.caret.page != row.page || session.caret.rect.minY != row.rect.minY { throw Fault(kind: "줄의 끝으로 갔는데 다른 줄이다", detail: "\(row) → \(session.caret)") }
        case .text(let text): try typing(text) { view.insertText(text, replacementRange: nowhere) }
        case .hangul(let text, let marked): try typing(text) { marked ? compose(text) : replace(text) }
        case .half(let text, let isEnded):
            func mark() { view.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0), replacementRange: nowhere) }
            if isEnded { try typing(text) { mark(); view.unmarkText() } } else { mark() }
        case .click(let at, let count, let modifiers):
            mouse(.leftMouseDown, inside(at), count, modifiers)
            mouse(.leftMouseUp, inside(at), count, modifiers)
        case .drag(let from, let to): drag(inside(from), inside(to))
        case .dragUnits(let from, let to, let clicks):
            let page = view.visiblePages.first ?? 0
            // 이 쪽에서 글이 보이는 문단들의 첫 글자
            let shown = session.paragraphs.compactMap { own in session.areas(from: "\(own.at)@0", to: "\(own.at)@1").first { $0.page == page && $0.rect.width > 2 }.map { (own.at, $0) } }
            guard shown.count > 1, session.repeated(onPage: page) == nil else { return view.finishComposing() }
            let (start, end) = (shown[Int(from * Double(shown.count))], shown[Int(to * Double(shown.count))])
            func middle(_ place: PagePlace) -> CGPoint { let own = view.viewRect(place); return CGPoint(x: own.midX, y: own.midY) }
            let before = session.place
            drag(middle(start.1), middle(end.1), clicks)
            // 한 표 안의 두 글을 골랐으면 그 표가 통째로 골라지지 않는다.
            window.refreshNow()
            if let table = Self.table(around: start.0, end.0), let place = session.place, place != before, session.hasSelection, !place.from.hasPrefix(table + "/") { throw Fault(kind: "표 안에서 끌었는데 표가 통째로 골라졌다", detail: "\(start.0) → \(end.0): \(place)") }
        case .enter(let across, let footer):
            let page = view.visiblePages.first ?? 0
            guard let paper = session.paper(ofPage: page) else { return }
            let point = CGPoint(x: paper.left + across * (paper.width - paper.left - paper.right), y: footer ? paper.height - paper.bottom - paper.footer + 4 : paper.top + 4)
            let own = view.viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
            let wasInside = session.repeated(onPage: page) != nil
            for count in 1...2 { mouse(.leftMouseDown, own, count, []); mouse(.leftMouseUp, own, count, []) }
            if !wasInside, let kind = session.repeated(onPage: page)?.kind, kind != (footer ? .footer : .header) { throw Fault(kind: "두 번 누른 곳과 다른 글에 들어갔다", detail: "\(kind)") }
        case .grip(let which, let by):
            let page = view.visiblePages.first ?? 0
            guard let own = session.geometry(ofPage: page) else { return view.finishComposing() }
            let borders = own.tables.flatMap { table in
                table.columns.dropFirst().map { CGPoint(x: $0.at, y: table.rect.midY) } + table.rows.dropFirst().map { CGPoint(x: table.rect.midX, y: $0.at) }
            }
            let places = borders + own.objects.map { CGPoint(x: $0.rect.midX, y: $0.rect.midY) }
            guard !places.isEmpty else { return view.finishComposing() }
            let from = view.viewRect(PagePlace(page: page, rect: CGRect(origin: places[Int(which * Double(places.count))], size: .zero))).origin
            drag(from, CGPoint(x: from.x + by.width, y: from.y + by.height))
        case .pick(let which):
            let page = view.visiblePages.first ?? 0
            guard let own = session.geometry(ofPage: page)?.objects, !own.isEmpty else { return view.finishComposing() }
            let rect = view.viewRect(PagePlace(page: page, rect: own[Int(which * Double(own.count))].rect))
            mouse(.leftMouseDown, CGPoint(x: rect.minX + 1, y: rect.minY + 1), 1, [])
            mouse(.leftMouseUp, CGPoint(x: rect.minX + 1, y: rect.minY + 1), 1, [])
        case .go(let which, let offset):
            let all = session.paragraphs
            guard !all.isEmpty else { return }
            let own = all[Int(which * Double(all.count))]
            view.finishComposing()
            // 한 글자의 가운데에는 서지 않는다.
            let (text, offset) = (own.text as NSString, Int(offset * Double(own.text.utf16.count)))
            let at = "\(own.at)@\(offset < text.length ? text.rangeOfComposedCharacterSequence(at: offset).location : offset)"
            try? session.select(from: at, to: at)
            view.refresh()
        case .throughGuide(let forward):
            view.finishComposing()
            guard let field = session.fields.first(where: { $0.kind == "click_here" && $0.text.isEmpty }) else { return }
            let parts = field.at.split(separator: "@")
            let inside = "\(parts[0])@\((Int(parts.last ?? "0") ?? 0) + 1)"
            try session.select(from: inside, to: inside)
            view.refresh()
            let place = session.place
            press(forward ? 0x7C : 0x7B, forward ? "\u{F703}" : "\u{F702}", [.option, .function, .numericPad])
            if session.place == place { throw Fault(kind: "⌥←→가 갇혔다", detail: inside) }
        case .replaceAll(let paste):
            view.finishComposing()
            view.selectAll(nil)
            guard paste else { return try typing("새 글") { view.insertText("새 글", replacementRange: nowhere) } }
            view.board.clear()
            view.board.put("붙인 글", .string)
            try typing("붙인 글") { view.paste(nil) }
        case .zoom(let zoom): view.setZoom(zoom)
        case .command(let id):
            window.refreshNow()
            guard CommandTable[id].unavailable(in: window.state) == nil else { return view.finishComposing() }
            if id == "edit.paste" || id == "edit.paste.text", view.board.text(.string) == nil { return view.finishComposing() }
            // 개체가 든 것은 글로 옮긴 꼴이 붙은 모습과 다르다.
            let picked = session.context?.selected.kind
            if id == "edit.copy" || id == "edit.cut" { (isPlainCopy, isObjectCopy) = (picked == .text && isInParagraph && (session.paragraphText as NSString).substring(with: session.paragraphSelection) == session.clipboard?.text, picked == .object) }
            let pasted = id == "edit.paste.text" || id == "edit.paste" && isPlainCopy ? view.board.text(.string) : nil
            let place = session.place
            // 표 안의 ⌃↩은 줄 추가라 다른 명령이다.
            if let (code, typed, modifiers) = Step.keys[id], id != "page.break.page" || session.context?.table == nil { press(code, typed, modifiers) } else { window.perform(id) }
            // 고칠 수 없는 곳이면 아무 일도 없다.
            if place == session.place { break }
            if id == "edit.paste", isObjectCopy, !(session.paragraphText as NSString).substring(to: session.caretOffset).hasSuffix("\u{FFFC}") { throw Fault(kind: "붙인 개체 뒤에 커서가 없다", detail: session.place?.to ?? "") }
            // 붙인 뒤의 커서는 붙인 글의 바로 뒤다.
            if let last = pasted?.split(separator: "\n", omittingEmptySubsequences: false).last, session.context?.selected.kind == .caret, !last.isEmpty {
                let before = (session.paragraphText as NSString).substring(to: session.caretOffset).replacingOccurrences(of: "\u{FFFC}", with: "")
                if !before.hasSuffix(last) { throw Fault(kind: "붙인 뒤 커서가 붙인 글 뒤에 없다", detail: "‘\(last)’ ‘\(before)’") }
            }
        }
        window.refreshNow()
    }

    private let nowhere = NSRange(location: NSNotFound, length: 0)

    private func press(_ code: UInt16, _ typed: String, _ modifiers: NSEvent.ModifierFlags) {
        let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: window.window?.windowNumber ?? 0, context: nil, characters: typed, charactersIgnoringModifiers: typed, isARepeat: false, keyCode: code)!
        if modifiers.isDisjoint(with: [.command, .control]) || !view.performKeyEquivalent(with: event) { view.keyDown(with: event) }
    }

    private func inside(_ at: CGPoint) -> CGPoint { CGPoint(x: view.visibleRect.minX + at.x * view.visibleRect.width, y: view.visibleRect.minY + at.y * view.visibleRect.height) }

    private func mouse(_ type: NSEvent.EventType, _ point: CGPoint, _ clicks: Int, _ modifiers: NSEvent.ModifierFlags) {
        let event = NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: window.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1)!
        switch type {
        case .leftMouseDown: view.mouseDown(with: event)
        case .leftMouseDragged: view.mouseDragged(with: event)
        default: view.mouseUp(with: event)
        }
    }

    private func drag(_ from: CGPoint, _ to: CGPoint, _ clicks: Int = 1) {
        mouse(.leftMouseDown, from, clicks, [])
        window.refreshNow()
        for part in [0.3, 0.7, 1] { mouse(.leftMouseDragged, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part), clicks, []) }
        mouse(.leftMouseUp, to, clicks, [])
    }

    /// 두 주소를 함께 품은 가장 안쪽 표
    private static func table(around a: String, _ b: String) -> String? {
        let common = zip(a.split(separator: "/"), b.split(separator: "/")).prefix { $0 == $1 }.map(\.0)
        return common.lastIndex { $0.hasPrefix("t") }.map { common[...$0].joined(separator: "/") }
    }

    // MARK: 글자 넣기

    /// 음절 하나를 치는 동안 화면에 보이는 것들: ㅎ → 하 → 한
    private func stages(_ syllable: Character) -> [String] {
        guard let code = syllable.unicodeScalars.first?.value, (0xAC00...0xD7A3).contains(code) else { return [String(syllable)] }
        let (own, initials) = (code - 0xAC00, Array("ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ"))
        let open = String(UnicodeScalar(code - own % 28)!)
        return [String(initials[Int(own / 588)]), open] + (own % 28 == 0 ? [] : [String(syllable)])
    }

    private func compose(_ text: String) {
        for own in text {
            for stage in stages(own) { view.setMarkedText(stage, selectedRange: NSRange(location: 1, length: 0), replacementRange: nowhere) }
            view.insertText(String(own), replacementRange: nowhere)
        }
    }

    /// macOS의 두벌식: 자모를 넣고 그 글자를 바꿔 넣는다.
    private func replace(_ text: String) {
        for own in text {
            for (index, stage) in stages(own).enumerated() {
                let at = view.selectedRange()
                // 엔진이 거절한 자리에서는 입력기도 고쳐 넣을 글자가 없다.
                guard index == 0 || at.location > 0 && refusals.isEmpty else { return }
                view.insertText(stage, replacementRange: index == 0 ? nowhere : NSRange(location: at.location - 1, length: 1))
            }
        }
    }

    /// 친 글이 커서 자리에 그대로 들어가고, 고른 글만 없어지는가
    private func typing(_ text: String, _ work: () -> Void) throws {
        view.finishComposing()
        let (before, range) = (session.paragraphText as NSString, session.paragraphSelection)
        let kind = session.context?.selected.kind
        let isPlain = kind == .caret || kind == .text && isInParagraph
        refusals = []
        let first = kind == .text ? session.place.map { Self.path($0.from) } : nil
        work()
        guard refusals.isEmpty else { return }
        if let first, let now = session.place, Self.path(now.to) != first { throw Fault(kind: "고른 것의 처음이 아닌 곳에 들어갔다", detail: "\(first)이어야 하는데 \(now.to)") }
        let (after, now) = (session.paragraphText as NSString, session.paragraphSelection)
        guard now.length == 0 else { throw Fault(kind: "친 뒤에 고른 것이 남았다", detail: "\(now)") }
        let width = text.utf16.count
        guard now.location >= width, after.substring(with: NSRange(location: now.location - width, length: width)) == text else { throw Fault(kind: "친 글이 커서 앞에 없다", detail: "‘\(text)’ → ‘\(after)’@\(now.location)") }
        guard isPlain, NSMaxRange(range) <= before.length, !before.substring(with: range).contains("\u{FFFC}") else { return }
        let expected = before.replacingCharacters(in: range, with: text)
        // 빈 누름틀에 치면 안내문이 사라진다. 안내문은 문서의 글이 아니다.
        func own(_ text: String) -> String { text.replacingOccurrences(of: Mixed.guide, with: "") }
        guard own(after as String) == own(expected) else { throw Fault(kind: "친 글 말고 다른 것이 바뀌었다", detail: "‘\(expected)’이어야 하는데 ‘\(after)’") }
    }

    /// 캡션 안의 미주와, 감추었거나 다른 것으로 바뀐 머리말은 어느 쪽에도 놓이지 않는다.
    static func isOffScreen(_ address: String, in session: EngineSession) -> Bool {
        if address.contains("/t"), address.contains("/n") { return session.caret.rect.height == 0 }
        // 다른 머리말로 바뀌었거나 감추어 어느 쪽에도 보이지 않는 것
        return ["/h", "/f", "/m"].contains(where: address.contains) && !(0..<session.pageCount).contains { session.repeated(onPage: $0) != nil }
    }

    /// 커서가 있는 문단의 글만 골랐는가. 표 안의 커서로 표를 통째로 골랐으면 커서의 문단은 고른 글이 아니다.
    private var isInParagraph: Bool {
        guard let place = session.place else { return false }
        let range = session.paragraphSelection
        return Self.path(place.from) == Self.path(place.to) && Int(place.from.split(separator: "@")[1]) == range.location && Int(place.to.split(separator: "@")[1]) == NSMaxRange(range)
    }

    private static func path(_ address: String) -> Substring { address.split(separator: "@").first ?? "" }

    // MARK: 지켜야 할 것

    private func check(_ step: Step, from before: Place?) throws {
        if let own = refusals.first(where: { $0.contains("내부 오류") }) { throw Fault(kind: "엔진 안에서 오류가 났다", detail: own) }
        // 화면에서 고를 수 있는 것은 모두 고칠 수 있어야 한다.
        if let own = refusals.first(where: { $0.contains("칸을 넘는") }) { throw Fault(kind: "고를 수 있는데 고칠 수 없다", detail: own) }
        if ProcessInfo.processInfo.environment["DOOCOM_WANDER_REFUSALS"] != nil { refusals.forEach { print("거절: \($0) ← \(step)") } }
        let caret = session.caret
        guard let place = session.place, let context = session.context else { throw Fault(kind: "커서의 자리를 말하지 못한다", detail: "") }
        if Self.isOffScreen(place.to, in: session) { return }
        guard caret.rect.height > 0, caret.rect.minX.isFinite, view.pageFrames.indices.contains(caret.page) else { throw Fault(kind: "커서를 그릴 네모가 없다", detail: "\(place) \(caret)") }
        let range = session.paragraphSelection
        guard NSMaxRange(range) <= session.paragraphText.utf16.count else { throw Fault(kind: "선택이 문단 밖이다", detail: "\(range)") }
        switch step {
        case .half(_, isEnded: false), .zoom: break
        default: if view.hasMarkedText() { throw Fault(kind: "조합이 남았다", detail: "\(view.markedRange())") }
        }
        // 각주에서 본문까지처럼 다른 글에 걸친 선택은 그 사이에 보이는 글이 없을 수 있고, 줄 끝에서 넘친 빈칸과 한글의 채움 문자는 너비가 없다.
        let isBlank = (session.paragraphText as NSString).substring(with: range).unicodeScalars.allSatisfy { $0.properties.isWhitespace || $0.properties.generalCategory == .privateUse }
        if session.hasSelection, session.selectionAreas.isEmpty, Self.path(place.from) == Self.path(place.to), !isBlank { throw Fault(kind: "고른 것이 화면에 없다", detail: "\(place) \(context.selected)") }
        // 자판으로 한 일의 자리는 화면에 보여야 한다.
        switch step {
        case .key, .hangul, .text, .go, .command("edit.undo"), .command("edit.redo"), .command("edit.paste"), .command("edit.paste.text"):
            guard place != before || view.hasMarkedText() else { break }
            // 쪽보다 큰 표는 종이 밖으로 넘친다.
            guard view.pageFrames[caret.page].intersects(view.viewRect(caret).insetBy(dx: -1, dy: -1)) else { break }
            // 되돌린 뒤에는 커서 대신 바뀐 곳이 보이면 된다.
            let shown = ([caret] + session.touched(near: 0...session.pageCount)).contains { view.visibleRect.intersects(view.viewRect($0).insetBy(dx: -1, dy: -1)) }
            if !shown, view.viewRect(caret).minX < view.bounds.maxX { throw Fault(kind: "커서가 화면 밖이다", detail: "\(place) \(view.viewRect(caret)) \(view.visibleRect)") }
        default: break
        }
    }

    /// 끝까지 되돌리면 처음과 같고, 끝까지 다시 하면 마지막과 같은가
    private func rewind(to start: [String]) throws {
        view.finishComposing()
        // 되돌린 채로 끝났을 수 있다.
        while session.redo() {}
        let end = contents
        while session.undo() {}
        if contents != start { throw Fault(kind: "끝까지 되돌려도 처음과 다르다", detail: Self.difference(start, contents)) }
        if session.state?.modified != false { throw Fault(kind: "되돌렸는데 고친 문서라고 한다", detail: "") }
        while session.redo() {}
        if contents != end { throw Fault(kind: "끝까지 다시 해도 마지막과 다르다", detail: Self.difference(end, contents)) }
    }

    private static func difference(_ a: [String], _ b: [String]) -> String {
        let at = zip(a, b).enumerated().first { $1.0 != $1.1 }?.offset ?? min(a.count, b.count)
        return "\(a.indices.contains(at) ? a[at] : "없음") ≠ \(b.indices.contains(at) ? b[at] : "없음")"
    }

    // MARK: 창이 하는 일은 창에 맡기고, 거절은 소리 내지 않고 적는다.

    func pageViewDidChange(contentChanged: Bool) { window.pageViewDidChange(contentChanged: contentChanged) }
    func pageView(_ view: PageView, refused reason: String) { refusals.append(reason) }
    func pageView(_ view: PageView, handles event: NSEvent) -> Bool { window.pageView(view, handles: event) }
    func pageView(_ view: PageView, run call: EngineCall) { do { try window.runThrowing(call) } catch { refusals.append(error.localizedDescription) } }
    func pageView(_ view: PageView, menuFor event: NSEvent) -> NSMenu? { nil }
    func pageViewDidScrollOrZoom() { window.pageViewDidScrollOrZoom() }
    func pageView(_ view: PageView, opensLinkOnPage page: Int, at point: CGPoint) -> Bool { false }
    func pageView(_ view: PageView, allows command: CommandID) -> Bool { window.pageView(view, allows: command) }
}
