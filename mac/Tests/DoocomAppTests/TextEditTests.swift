import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 같은 글에 같은 키를 눌렀을 때 macOS의 글 상자(`NSTextView`, TextEdit이 쓰는 것)와 같은 곳에 서는가
@MainActor
struct TextEditTests {
    private nonisolated static let lines = ["우리 기관은 한글 문서를", "Mac에서 English words와 1234 kg, 12.5% (괄호) 끝.", "", "같은 문단", "같은 문단", "사이에 😀 이모지", "마지막"]
    private let session: EngineSession
    private let view: PageView
    private let model = NSTextView(frame: CGRect(x: 0, y: 0, width: 2000, height: 1000))
    /// 문단마다 첫 글자의 자리. 첫 문단의 앞에는 보이지 않는 구역 정보가 있다.
    private let hidden: Int

    init() throws {
        session = try EngineSession(newDocument: "hwpx")
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string(Self.lines.joined(separator: "\n"))])])
        try session.select(from: "s1/p1@0", to: "s1/p1@0")
        hidden = session.paragraphSelection.location
        view = PageView(session: session)
        view.setFrameSize(NSSize(width: 900, height: 900))
        model.string = Self.lines.joined(separator: "\n")
    }

    /// 문서 전체에서의 자리
    private func global(_ address: String) -> Int {
        let parts = address.dropFirst("s1/p".count).split(separator: "@")
        let (paragraph, offset) = (Int(parts[0])!, Int(parts[1])!)
        let before = session.paragraphs.prefix(paragraph - 1).enumerated().reduce(0) { $0 + $1.element.text.utf16.count - ($1.offset == 0 ? hidden : 0) + 1 }
        return before + offset - (paragraph == 1 ? hidden : 0)
    }

    private var range: NSRange {
        let place = session.place!
        return NSRange(location: global(place.from), length: global(place.to) - global(place.from))
    }

    private var text: String { session.paragraphs.enumerated().map { $0.offset == 0 ? String(($0.element.text as NSString).substring(from: hidden)) : $0.element.text }.joined(separator: "\n") }

    private func put(_ at: Int) throws {
        var (rest, paragraph) = (at, 0)
        while rest > Self.lines[paragraph].utf16.count { rest -= Self.lines[paragraph].utf16.count + 1; paragraph += 1 }
        let address = "s1/p\(paragraph + 1)@\(rest + (paragraph == 0 ? hidden : 0))"
        try session.select(from: address, to: address)
        model.setSelectedRange(NSRange(location: at, length: 0))
    }

    private func shown(_ range: NSRange) -> String {
        let units = Array(model.string.utf16)
        func part(_ from: Int, _ to: Int) -> String { String(decoding: units[max(0, from)..<min(units.count, to)], as: UTF16.self) }
        let (start, end) = (range.location, NSMaxRange(range))
        return "\(part(start - 12, start))[\(part(start, end))]\(part(end, end + 12))".replacingOccurrences(of: "\n", with: "⏎")
    }

    private nonisolated static let moves: [[String]] = [
        ["moveWordRight:"], ["moveWordLeft:"], ["moveWordRightAndModifySelection:", "moveWordLeftAndModifySelection:"], ["moveWordLeftAndModifySelection:", "moveWordRightAndModifySelection:"], ["moveWordRightAndModifySelection:", "moveWordRight:"],
        ["moveWordRightAndModifySelection:", "moveWordLeft:"], ["moveBackward:", "moveToBeginningOfParagraph:"], ["moveForward:", "moveToEndOfParagraph:"], ["moveParagraphBackwardAndModifySelection:"], ["moveParagraphForwardAndModifySelection:"],
        ["moveToBeginningOfParagraphAndModifySelection:"], ["moveToEndOfParagraphAndModifySelection:"], ["moveBackwardAndModifySelection:"], ["moveForwardAndModifySelection:"], ["moveWordForward:"], ["moveWordBackward:"], ["moveWordForwardAndModifySelection:"], ["moveWordBackwardAndModifySelection:"],
    ]

    @Test("옮기고 고르는 키", arguments: moves)
    func moving(keys: [String]) throws {
        var faults: [String] = []
        // 낱말의 가운데에서 되돌아오면 글 상자만 고르기 시작한 곳까지 낱말로 넓힌다. 한글처럼 시작한 곳을 지키므로 그 둘은 낱말의 끝에서만 견준다.
        let returns = keys.count == 2 && keys.allSatisfy { $0.hasPrefix("moveWord") && $0.hasSuffix("AndModifySelection:") }
        for at in returns ? [0, 2, 3, 6, 7, 9, 10, 13] : Array(0...model.string.utf16.count) where model.string.utf16.count == at || !UTF16.isTrailSurrogate((model.string as NSString).character(at: at)) {
            try put(at)
            for key in keys { view.doCommand(by: Selector(key)); model.doCommand(by: Selector(key)) }
            if range != model.selectedRange() { faults.append("\(at): \(shown(range))  글 상자: \(shown(model.selectedRange()))") }
        }
        #expect(faults.isEmpty, "\(keys): \(faults.count)\n\(faults.prefix(6).joined(separator: "\n"))")
    }

    @Test("지우는 키", arguments: ["deleteWordForward:", "deleteWordBackward:", "deleteToBeginningOfLine:", "deleteToEndOfLine:", "deleteToEndOfParagraph:"])
    func deleting(key: String) throws {
        var faults: [String] = []
        let whole = model.string
        for at in [0, 3, 5, 13, 14, 16, 20, 40, 52, 53, 54, 55, 56, 57, 60, whole.utf16.count] {
            try put(at)
            view.doCommand(by: Selector(key)); model.doCommand(by: Selector(key))
            if text != model.string || range != model.selectedRange() { faults.append("\(at): ‘\(text.prefix(70))’ \(range)\n   글 상자: ‘\(model.string.prefix(70))’ \(model.selectedRange())") }
            while session.state?.canUndo == true, text != whole { session.undo() }
            model.string = whole
        }
        #expect(faults.isEmpty, "\(key): \(faults.count)\n\(faults.prefix(4).joined(separator: "\n"))")
    }

    @Test("두 번 누르면 고르는 낱말")
    func words() throws {
        var faults: [String] = []
        var start = 0
        for (number, line) in Self.lines.enumerated() {
            for at in 0..<line.utf16.count where !UTF16.isTrailSurrogate((line as NSString).character(at: at)) {
                let first = number == 0 ? hidden : 0
                let width = (line as NSString).rangeOfComposedCharacterSequence(at: at).length
                let area = try #require(session.areas(from: "s1/p\(number + 1)@\(at + first)", to: "s1/p\(number + 1)@\(at + first + width)").first)
                let expected = model.selectionRange(forProposedRange: NSRange(location: start + at, length: 0), granularity: .selectByWord)
                // 글자의 왼쪽을 누르든 오른쪽을 누르든 그 글자가 든 낱말이다.
                for part in [0.2, 0.8] {
                    let point = view.viewRect(PagePlace(page: area.page, rect: CGRect(x: area.rect.minX + area.rect.width * part, y: area.rect.midY, width: 0, height: 0))).origin
                    let event = try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: view.convert(point, to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 2, pressure: 1))
                    view.mouseDown(with: event)
                    if range != expected { faults.append("\(part) \(shown(range))  글 상자: \(shown(expected))") }
                }
            }
            start += line.utf16.count + 1
        }
        #expect(faults.isEmpty, "\(faults.count)\n\(faults.prefix(12).joined(separator: "\n"))")
    }
}
