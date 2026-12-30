import AppKit
import DesignSystem
import DoocomKit

/// 옛 글의 줄(`−`)과 지금 글의 줄(`+`). 비교의 목록, 두컴 AI의 카드, 종이 위에 뜨는 판이 같은 것을 보인다.
struct DiffLine: Equatable {
    enum Sign: Equatable { case removed, added, plain }
    var sign: Sign
    /// 바뀐 글과, 어디인지 알 만큼의 앞뒤
    var head = "", body = "", tail = ""
    /// 앞뒤가 없고 짝도 없으면 온통 새 글이거나 지운 글이다. 한 겹 더 칠해도 가리키는 것이 없다.
    var isWhole = false
    /// 길어서 뒤를 잘랐다.
    var isCut = false
    /// 앞의 토막과 조금 떨어진다. 붙어 있으면 어느 `−`와 어느 `+`가 짝인지 모른다.
    var isApart = false

    var text: String { head + body + tail }
}

extension DiffLine {
    /// 토막 하나의 줄들. 더하기만 했으면 `+`만, 지우기만 했으면 `−`만이다.
    static func of(_ own: TextChange, isApart: Bool = false) -> [DiffLine] {
        // 띄어쓰기만 바뀐 것은 보이지 않는다. 자리를 보인다.
        let seen = { (text: String) in text.allSatisfy(\.isWhitespace) ? String(text.map { $0.isNewline ? "⏎" : "␣" }) : text.replacing("\n", with: " ⏎ ") }
        let isAlone = own.before.isEmpty || own.after.isEmpty
        let isWhole = isAlone && own.head.isEmpty && own.tail.isEmpty
        return [(Sign.removed, own.before), (.added, own.after)].filter { !$0.1.isEmpty }.map { DiffLine(sign: $0.0, head: own.head, body: seen($0.1), tail: own.tail, isWhole: isWhole, isCut: own.isCut && $0.1.count >= 400) }.enumerated().map { nth, line in
            var line = line
            line.isApart = isApart && nth == 0
            return line
        }
    }

    /// 한 곳의 줄들. 접혔으면 첫 토막만이다.
    static func of(_ spot: ReviewSpot, isOpen: Bool, isFile: Bool = false) -> [DiffLine] {
        guard !spot.changes.isEmpty else { return [DiffLine(sign: .plain, body: ReviewWords.summary(spot, isFile: isFile))] }
        guard isOpen else { return of(spot.changes[0]) }
        let left = spot.changeCount - spot.changes.count
        let lines = spot.changes.enumerated().flatMap { of($1, isApart: $0 > 0) }
        return lines + (left > 0 ? [DiffLine(sign: .plain, body: "이 밖에 \(left.formatted())곳")] : [])
    }
}

@MainActor
final class DiffLines: NSView {
    let lines: [DiffLine]
    /// 저마다 한 줄에 맞춘다. 아니면 온 글을 여러 줄로 보인다.
    private let isCompact: Bool
    /// 첫 줄의 끝에 적을 말('외 2')
    private let more: String?
    private let ground: NSColor?
    /// 글 하나를 이만큼의 줄까지만 보인다. 없으면 옛 글은 끝까지다.
    private let limit: Int?
    /// 마지막으로 잰 폭과 줄마다의 높이
    private var measured: (width: CGFloat, heights: [CGFloat])?

    /// 접힌 줄의 높이. 목록이 줄을 만들지 않고도 제 높이를 안다.
    static let height: CGFloat = 20
    private static let left: CGFloat = 19
    private static let right: CGFloat = 6
    private static let pad: CGFloat = 3
    private static let apart: CGFloat = 4
    /// 펼쳐도 지금 글은 이만큼까지다. 온 글이 종이에 있다. 옛 글은 여기에만 있으므로 끝까지 보인다.
    private static let most: CGFloat = 12
    private static let font = Typeface.body

    init(_ lines: [DiffLine], isCompact: Bool, more: String? = nil, ground: NSColor? = nil, limit: Int? = nil) {
        (self.lines, self.isCompact, self.more, self.ground, self.limit) = (lines, isCompact, more, ground, limit)
        super.init(frame: .zero)
        setContentHuggingPriority(.required, for: .vertical)
        setContentCompressionResistancePriority(.required, for: .vertical)
        setAccessibilityElement(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: height(in: bounds.width)) }

    override func setFrameSize(_ newSize: NSSize) {
        let old = frame.width
        super.setFrameSize(newSize)
        if !isCompact, old != newSize.width { invalidateIntrinsicContentSize() }
        needsDisplay = true
    }

    /// 이 폭에서의 높이
    func height(in width: CGFloat) -> CGFloat { zip(lines, heights(in: width)).reduce(0) { $0 + $1.1 + ($1.0.isApart ? Self.apart : 0) } }

    /// 접히지 않고 다 보이는 폭
    var widest: CGFloat { (lines.map { Self.width($0.text) }.max() ?? 0).rounded(.up) + Self.left + Self.right + 2 }

    private func heights(in width: CGFloat) -> [CGFloat] {
        if isCompact { return lines.map { _ in Self.height } }
        if let measured, measured.width == width { return measured.heights }
        let room = CGSize(width: max(40, width - Self.left - Self.right), height: .greatestFiniteMagnitude)
        let one = NSLayoutManager().defaultLineHeight(for: Self.font)
        let own = lines.map { line in
            let whole = told(line, wraps: true).boundingRect(with: room, options: [.usesLineFragmentOrigin]).height
            let most = limit.map { CGFloat($0) } ?? (line.sign == .removed ? .infinity : Self.most)
            return min(whole, one * most).rounded(.up) + Self.pad * 2
        }
        measured = (width, own)
        return own
    }

    // MARK: 글

    private static func fills(_ sign: DiffLine.Sign) -> (line: NSColor, word: NSColor, sign: NSColor)? {
        switch sign {
        case .removed: (Palette.removedFill, Palette.removedWord, Palette.removed)
        case .added: (Palette.addedFill, Palette.addedWord, Palette.added)
        case .plain: nil
        }
    }

    private func told(_ line: DiffLine, wraps: Bool) -> NSAttributedString {
        let (out, style) = (NSMutableAttributedString(), NSMutableParagraphStyle())
        (style.lineBreakMode, style.lineBreakStrategy) = (wraps ? .byWordWrapping : .byClipping, .hangulWordPriority)
        let base: [NSAttributedString.Key: Any] = [.font: Self.font, .foregroundColor: Palette.text, .paragraphStyle: style]
        out.append(NSAttributedString(string: line.head, attributes: base))
        var word = base
        if !line.isWhole, let fills = Self.fills(line.sign) { word[.backgroundColor] = fills.word }
        out.append(NSAttributedString(string: line.body, attributes: word))
        out.append(NSAttributedString(string: line.tail + (line.isCut ? "…" : ""), attributes: base))
        return out
    }

    private static func width(_ text: String) -> CGFloat { (text as NSString).size(withAttributes: [.font: font]).width }

    /// 한 줄에 맞춘다. 바뀐 말이 보이는 것이 먼저라 뒤의 말, 앞의 말, 바뀐 말의 끝 차례로 줄인다. 짝이 되는 두 줄은 앞의 말을 똑같이 줄여, 바뀐 말이 위아래로 나란하다.
    static func fitted(_ lines: [DiffLine], in room: CGFloat) -> [DiffLine] {
        let body = lines.map { width($0.body) }.max() ?? 0
        let head = lines.first?.head ?? ""
        let shared = width(head) + body <= room ? head : cut(head, to: max(0, room - body), keepsEnd: true)
        return lines.map { line in
            var own = line
            own.head = lines.allSatisfy({ $0.head == head }) ? shared : cut(line.head, to: max(0, room - body), keepsEnd: true)
            let left = room - width(own.head)
            own.body = cut(line.body, to: left, keepsEnd: false)
            own.tail = own.body == line.body ? cut(line.tail + (line.isCut ? "…" : ""), to: left - width(own.body), keepsEnd: false) : ""
            own.isCut = false
            return own
        }
    }

    /// 폭에 들어가는 만큼만. 자른 쪽에 `…`을 둔다.
    private static func cut(_ text: String, to room: CGFloat, keepsEnd: Bool) -> String {
        guard width(text) > room else { return text }
        let letters = Array(text)
        var (low, high) = (0, letters.count)
        let made = { (count: Int) in keepsEnd ? "…" + String(letters.suffix(count)) : String(letters.prefix(count)) + "…" }
        while low < high {
            let middle = (low + high + 1) / 2
            if width(made(middle)) <= room { low = middle } else { high = middle - 1 }
        }
        return low == 0 ? "" : made(low)
    }

    // MARK: 그리기

    override func draw(_ dirtyRect: NSRect) {
        var y: CGFloat = 0
        let note = more.map { NSAttributedString(string: $0, attributes: [.font: Typeface.label, .foregroundColor: Palette.secondaryText]) }
        let noteRoom = note.map { $0.size().width.rounded(.up) + 6 } ?? 0
        let shown = isCompact ? Self.fitted(lines, in: bounds.width - Self.left - Self.right - noteRoom) : lines
        for (index, (line, height)) in zip(shown, heights(in: bounds.width)).enumerated() {
            if line.isApart { y += Self.apart }
            let box = CGRect(x: 0, y: y, width: bounds.width, height: height)
            y += height
            guard box.intersects(dirtyRect) else { continue }
            let isPlain = line.sign == .plain
            if let fills = Self.fills(line.sign) {
                // 고른 줄의 파란 바탕에 겹치면 빨강과 초록이 탁해진다.
                if let ground { ground.setFill(); box.fill(using: .sourceOver) }
                fills.line.setFill()
                box.fill(using: .sourceOver)
                NSAttributedString(string: line.sign == .added ? "+" : "−", attributes: [.font: Typeface.strong, .foregroundColor: fills.sign]).draw(at: CGPoint(x: 6, y: box.minY + Self.pad))
            }
            let left = isPlain ? 6 : Self.left
            let own = told(line, wraps: !isCompact)
            // 이미 폭에 맞춘 글이다. 네모를 주면 마지막 낱말이 다음 줄로 넘어가 사라질 수 있다.
            if isCompact { own.draw(at: CGPoint(x: left, y: box.minY + Self.pad)) } else { own.draw(with: CGRect(x: left, y: box.minY + Self.pad, width: box.width - left - Self.right, height: height - Self.pad), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine]) }
            if index == 0, let note { note.draw(at: CGPoint(x: box.maxX - noteRoom, y: box.minY + Self.pad + 1)) }
        }
    }
}
