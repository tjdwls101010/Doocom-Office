import AppKit
import DoocomKit

/// 문서 전체를 한 덩이의 글로 본 것. 화면을 읽어 주는 기능은 글 전체에서의 자리로 묻고, 엔진은 문단의 주소로 답한다.
struct SpokenText {
    let text: String
    private let paragraphs: [(at: String, start: Int, length: Int)]

    init(_ own: [TextParagraph]) {
        var text = ""
        var start = 0
        var list: [(String, Int, Int)] = []
        for paragraph in own {
            // 표나 그림의 자리는 소리 내어 읽을 것이 없다. 자리가 어긋나지 않게 빈칸 하나로 둔다.
            let plain = paragraph.text.replacing("\u{FFFC}", with: " ")
            list.append((paragraph.at, start, plain.utf16.count))
            text += plain + "\n"
            start += plain.utf16.count + 1
        }
        (self.text, paragraphs) = (text, list)
    }

    func address(of offset: Int) -> String? {
        guard let own = paragraphs.last(where: { $0.start <= offset }) else { return nil }
        return "\(own.at)@\(min(offset - own.start, own.length))"
    }

    func offset(of address: String) -> Int? {
        let parts = address.split(separator: "@")
        guard let at = parts.first, let own = paragraphs.first(where: { $0.at == at }) else { return nil }
        return own.start + min(parts.count > 1 ? Int(parts[1]) ?? 0 : 0, own.length)
    }
}

/// VoiceOver가 본문을 읽고, 옮기고, 고르게 한다.
extension PageView {
    private var spoken: SpokenText {
        if let spokenText { return spokenText }
        let own = SpokenText(session.paragraphs())
        spokenText = own
        return own
    }

    public override func isAccessibilityElement() -> Bool { true }
    public override func accessibilityRole() -> NSAccessibility.Role? { .textArea }
    public override func accessibilityLabel() -> String? { "본문" }
    public override func accessibilityValue() -> Any? { spoken.text }
    public override func accessibilityNumberOfCharacters() -> Int { spoken.text.utf16.count }

    public override func accessibilitySelectedTextRange() -> NSRange {
        guard let place = session.place, let from = spoken.offset(of: place.from), let to = spoken.offset(of: place.to) else { return NSRange(location: 0, length: 0) }
        return NSRange(location: from, length: to - from)
    }

    public override func setAccessibilitySelectedTextRange(_ range: NSRange) {
        guard let from = spoken.address(of: range.location), let to = spoken.address(of: NSMaxRange(range)) else { return }
        finishComposing()
        try? session.select(from: from, to: to)
        refresh()
    }

    public override func accessibilitySelectedText() -> String? { accessibilityString(for: accessibilitySelectedTextRange()) }

    public override func accessibilityString(for range: NSRange) -> String? {
        let text = spoken.text as NSString
        return text.substring(with: NSIntersectionRange(range, NSRange(location: 0, length: text.length)))
    }

    public override func accessibilityAttributedString(for range: NSRange) -> NSAttributedString? { accessibilityString(for: range).map(NSAttributedString.init) }

    public override func accessibilityFrame(for range: NSRange) -> NSRect {
        guard let window, let from = spoken.address(of: range.location), let to = spoken.address(of: NSMaxRange(range)) else { return .zero }
        let areas = session.areas(from: from, to: to).map(viewRect)
        guard let first = areas.first else { return .zero }
        return window.convertToScreen(convert(areas.dropFirst().reduce(first) { $0.union($1) }, to: nil))
    }

    /// 줄은 문단 하나로 센다. 읽을 때는 화면에서 어디서 줄이 바뀌었는지보다 문단이 뜻있는 단위다.
    public override func accessibilityLine(for index: Int) -> Int { (spoken.text as NSString).substring(to: min(index, spoken.text.utf16.count)).filter { $0 == "\n" }.count }

    public override func accessibilityRange(forLine line: Int) -> NSRange {
        let text = spoken.text as NSString
        var start = 0
        for _ in 0..<line { start = NSMaxRange(text.lineRange(for: NSRange(location: min(start, text.length), length: 0))) }
        return text.lineRange(for: NSRange(location: min(start, text.length), length: 0))
    }

    public override func accessibilityInsertionPointLineNumber() -> Int { accessibilityLine(for: accessibilitySelectedTextRange().location) }
    public override func accessibilityVisibleCharacterRange() -> NSRange { NSRange(location: 0, length: accessibilityNumberOfCharacters()) }
}
