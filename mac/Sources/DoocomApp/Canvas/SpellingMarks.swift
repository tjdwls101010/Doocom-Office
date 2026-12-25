import AppKit
import DoocomKit

/// 낱말의 맞춤법을 보는 것. macOS의 검사기를 쓰고, 시험은 대역을 쓴다.
@MainActor
protocol SpellChecking {
    /// 틀린 곳(UTF-16 범위)
    func mistakes(in text: String) -> [NSRange]
    func guesses(for word: String) -> [String]
    func learn(_ word: String)
    /// 이 문서에서만 맞는 말로 본다.
    func ignore(_ word: String)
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
    func ignore(_ word: String) { NSSpellChecker.shared.ignoreWord(word, inSpellDocumentWithTag: tag) }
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
        let pages = view.visiblePages
        guard let first = pages.first, let last = pages.last else { return }
        mistakes = view.session.paragraphs(onPages: first...last).flatMap { find(in: $0, view) }
        view.setNeedsDisplay(view.visibleRect)
    }

    private func find(in paragraph: TextParagraph, _ view: PageView) -> [Mistake] { checker.mistakes(in: paragraph.text).map { mistake($0, in: paragraph, view) } }

    private func mistake(_ range: NSRange, in paragraph: TextParagraph, _ view: PageView) -> Mistake {
        let (from, to) = ("\(paragraph.at)@\(range.location)", "\(paragraph.at)@\(NSMaxRange(range))")
        return Mistake(from: from, to: to, word: (paragraph.text as NSString).substring(with: range), areas: view.session.areas(from: from, to: to))
    }

    /// 고른 낱말이나 커서가 닿은 낱말이 틀렸으면 그것. 밑줄을 꺼 두었어도 본다.
    func mistakeHere(in view: PageView) -> Mistake? {
        guard let place = view.session.place, let (at, start) = Self.split(place.from), let (end, stop) = Self.split(place.to), at == end, let own = view.session.paragraphs(from: at, limit: 1).first else { return nil }
        return checker.mistakes(in: own.text).first { $0.location <= start && stop <= NSMaxRange($0) }.map { mistake($0, in: own, view) }
    }

    /// `s1/p3@5`를 문단과 글자 자리로. 고른 칸의 주소에는 글자 자리가 없다.
    private static func split(_ address: String) -> (at: String, offset: Int)? {
        let parts = address.split(separator: "@")
        return parts.first.map { (String($0), parts.count > 1 ? Int(parts[1]) ?? 0 : 0) }
    }

    // MARK: 다음 오류

    enum Search {
        case found(Mistake, wrapped: Bool), none
        /// 찾는 동안 글을 고치거나 커서를 옮겼다.
        case stopped
    }

    /// 한 번에 이만큼만 본다. 긴 문서를 끝까지 보는 동안에도 화면이 멈추지 않는다.
    private static let slice = Duration.milliseconds(25)
    private static let step = 40
    private var search = 0

    /// 커서 뒤의 첫 오류를 문서의 끝까지, 없으면 처음부터 커서까지 찾는다. 밑줄을 꺼 두었어도 찾는다. 찾는 동안 글을 고치거나 커서를 옮기면 그만둔다.
    func next(in view: PageView, _ finish: @escaping (Search) -> Void) {
        guard let place = view.session.place, let (at, offset) = Self.split(place.to) else { return finish(.none) }
        search += 1
        let (own, recorded) = (search, view.session.recorded)
        var (from, wrapped, isFirst) = (at, false, true)
        func look() {
            let clock = ContinuousClock()
            let began = clock.now
            repeat {
                // 다시 불렀으면 새로 찾는 쪽이 말한다. 닫은 창은 말할 곳이 없다.
                guard search == own, view.window != nil else { return }
                // 조합 중인 글자는 아직 기록도 커서도 바꾸지 않는다.
                guard view.session.recorded == recorded, view.session.place == place, !view.hasMarkedText() else { return finish(.stopped) }
                let some = view.session.paragraphs(from: from, limit: Self.step)
                for (index, paragraph) in some.enumerated() {
                    // 이어 물을 때의 첫 문단은 앞에서 본 것이다.
                    if index == 0, !isFirst { continue }
                    let found = checker.mistakes(in: paragraph.text)
                    let isHome = paragraph.at == at
                    if let range = found.first(where: { !isHome || (wrapped ? $0.location < offset : $0.location >= offset) }) { return finish(.found(mistake(range, in: paragraph, view), wrapped: wrapped)) }
                    if isHome, wrapped { return finish(.none) }
                }
                isFirst = false
                if some.count < Self.step {
                    guard !wrapped else { return finish(.none) }
                    (from, wrapped, isFirst) = ("s1/p1", true, true)
                } else if let last = some.last { from = last.at }
            } while clock.now - began < Self.slice
            RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated(look) }
        }
        look()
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
