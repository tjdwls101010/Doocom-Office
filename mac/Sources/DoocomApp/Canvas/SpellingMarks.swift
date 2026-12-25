import AppKit
import DoocomKit

/// 낱말의 맞춤법을 보는 것. macOS의 검사기를 쓰고, 시험은 대역을 쓴다.
@MainActor
protocol SpellChecking {
    /// 틀린 곳(UTF-16 범위)
    func mistakes(in text: String) -> [NSRange]
    func guesses(for word: String) -> [String]
    func learn(_ word: String)
}

/// 성진: macOS의 한국어 검사기는 놓치는 오류가 있다("갓다"). 더 나은 검사기를 쓰려면 이것만 바꾼다.
@MainActor
struct SystemSpellChecker: SpellChecking {
    private let tag = NSSpellChecker.uniqueSpellDocumentTag()

    func mistakes(in text: String) -> [NSRange] {
        let range = NSRange(location: 0, length: text.utf16.count)
        let found = NSSpellChecker.shared.check(text, range: range, types: NSTextCheckingResult.CheckingType.spelling.rawValue, options: nil, inSpellDocumentWithTag: tag, orthography: nil, wordCount: nil)
        return found.map(\.range).filter { range in
            // 한국어로 본 글에서는 영어 낱말이 모두 틀린 것으로 나온다. 한글이 없는 낱말은 영어로 다시 본다.
            let word = (text as NSString).substring(with: range)
            if word.unicodeScalars.contains(where: { ("가"..."힣").contains($0) || ("ㄱ"..."ㆎ").contains($0) }) { return true }
            return NSSpellChecker.shared.checkSpelling(of: word, startingAt: 0, language: "en", wrap: false, inSpellDocumentWithTag: tag, wordCount: nil).length > 0
        }
    }

    func guesses(for word: String) -> [String] {
        NSSpellChecker.shared.guesses(forWordRange: NSRange(location: 0, length: word.utf16.count), in: word, language: nil, inSpellDocumentWithTag: tag) ?? []
    }

    func learn(_ word: String) { NSSpellChecker.shared.learnWord(word) }
}

/// 보이는 쪽의 맞춤법 밑줄. 치는 동안에는 검사하지 않고, 손을 멈추면 보이는 문단만 본다.
@MainActor
final class SpellingMarks {
    struct Mistake { let from: String; let to: String; let word: String; let areas: [PagePlace] }

    var isOn = true
    var checker: SpellChecking = SystemSpellChecker()
    private(set) var mistakes: [Mistake] = []
    private var timer: Timer?

    /// 내용이 바뀌면 자리가 모두 어긋난다. 다시 검사할 때까지 밑줄을 거둔다.
    func forget() { mistakes = [] }

    func schedule(in view: PageView) {
        timer?.invalidate()
        guard isOn else { mistakes = []; view.setNeedsDisplay(view.visibleRect); return }
        timer = Timer.scheduledTimer(withTimeInterval: 0.6, repeats: false) { [weak self, weak view] _ in
            MainActor.assumeIsolated { view.map { self?.check(in: $0) } }
        }
    }

    func check(in view: PageView) {
        guard isOn, !view.hasMarkedText() else { return }
        let pages = Set(view.visiblePages.map { $0 + 1 })
        guard let first = pages.min(), let last = pages.max() else { return }
        // 앞쪽에서 시작해 이어지는 문단까지 본다.
        let shown = view.session.paragraphs.filter { ($0.page ?? 0) >= first - 1 && ($0.page ?? .max) <= last }
        mistakes = shown.flatMap { find(in: $0, view) }
        view.setNeedsDisplay(view.visibleRect)
    }

    private func find(in paragraph: TextParagraph, _ view: PageView) -> [Mistake] {
        checker.mistakes(in: paragraph.text).map { range in
            let (from, to) = ("\(paragraph.at)@\(range.location)", "\(paragraph.at)@\(NSMaxRange(range))")
            return Mistake(from: from, to: to, word: (paragraph.text as NSString).substring(with: range), areas: view.session.areas(from: from, to: to))
        }
    }

    func mistake(at point: CGPoint, in view: PageView) -> Mistake? { mistakes.first { $0.areas.contains { view.viewRect($0).insetBy(dx: 0, dy: -2).contains(point) } } }

    func draw(in view: PageView, _ dirty: CGRect) {
        NSColor.systemRed.setStroke()
        for area in mistakes.flatMap(\.areas) {
            let rect = view.viewRect(area)
            guard rect.insetBy(dx: 0, dy: -4).intersects(dirty) else { continue }
            let line = NSBezierPath()
            line.move(to: NSPoint(x: rect.minX, y: rect.maxY + 1))
            line.line(to: NSPoint(x: rect.maxX, y: rect.maxY + 1))
            line.lineWidth = 1.75
            line.lineCapStyle = .round
            line.setLineDash([0.1, 3.4], count: 2, phase: 0)
            line.stroke()
        }
    }
}
