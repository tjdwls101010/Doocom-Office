import AppKit
import DesignSystem

/// 읽는 글. 고르고 복사할 수 있고, 문서의 곳을 가리키는 말은 누를 수 있다.
@MainActor
final class Prose: NSTextView, NSTextViewDelegate {
    /// 답에 적힌 곳을 화면에 보일 말로. 없는 곳이면 `nil`이다. 처음부터 없던 곳은 적히지 않은 것처럼 빼고, 보이다가 없어진 곳(되돌렸거나 지운 문단)은 앞의 말을 누를 수 없는 글로 둔다. 빼면 "1쪽~2쪽"이 "1쪽~"이 된다.
    var named: (String) -> String? = { _ in nil }
    var onPlace: (String) -> Void = { _ in }
    private(set) var source = ""
    /// 아직 답으로 굳지 않은, 하는 중인 말이다. 자리와 크기는 그대로고 색만 옅다.
    var isQuiet = false { didSet { if isQuiet != oldValue { tint() } } }
    private var shown: [String: String] = [:]
    private var width: CGFloat = 0

    static func make() -> Prose {
        let container = NSTextContainer(size: CGSize(width: 100, height: CGFloat.greatestFiniteMagnitude))
        let (manager, storage) = (NSLayoutManager(), NSTextStorage())
        storage.addLayoutManager(manager)
        manager.addTextContainer(container)
        let own = Prose(frame: .zero, textContainer: container)
        (container.widthTracksTextView, container.lineFragmentPadding) = (false, 0)
        (own.isEditable, own.isSelectable, own.drawsBackground, own.textContainerInset) = (false, true, false, .zero)
        (own.isVerticallyResizable, own.isHorizontallyResizable) = (false, false)
        own.translatesAutoresizingMaskIntoConstraints = false
        own.delegate = own
        own.linkTextAttributes = [.cursor: NSCursor.pointingHand]
        own.setContentHuggingPriority(.required, for: .vertical)
        own.setContentCompressionResistancePriority(.required, for: .vertical)
        return own
    }

    /// `[s1/p12]`나 `[s1/p4/t1/r2c3/p1]`
    private static let place = /\[(s\d+\/p\d+(?:\/[a-z0-9]+)*(?:@\d+)?)\]/

    /// 주소를 그때의 쪽 번호로 굳힌 글. 보관한 대화를 다시 열 때는 문서가 달라져 있어 주소가 다른 곳을 가리킨다.
    static func settled(_ text: String, _ page: (String) -> Int?) -> String { placed(text) { page($0).map { "\($0)쪽" } } }

    /// 한 줄로 줄여 보일 글. 곳은 쪽 번호로 굳히고 마크다운의 기호는 걷는다.
    static func plain(_ text: String, _ page: (String) -> Int?) -> String {
        Block.read(settled(text, page)).map { draw($0).string }.joined(separator: " ").split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }

    /// 찾을 때 볼 글. 화면의 모습은 만들지 않고 마크다운의 부호만 걷는다. 표의 칸 사이는 빈칸이 된다. 모습까지 만드는 `plain`은 답 하나에 몇 ms가 들어 200개의 대화에는 쓸 수 없다.
    nonisolated static func bare(_ text: String) -> String {
        var out = ""
        for line in text.split(separator: "\n", omittingEmptySubsequences: true) {
            let own = line.drop { $0 == "#" || $0 == ">" || $0 == " " }
            // 표의 머리와 몸을 가르는 줄(`|---|:--|`)
            if !own.isEmpty, own.allSatisfy({ "|-: ".contains($0) }) { continue }
            out += (out.isEmpty ? "" : "\n") + own.replacing("|", with: " ").replacing("**", with: "").replacing("`", with: "")
        }
        return out
    }

    /// 코드의 원문은 그대로 두고 글에 적힌 곳만 바꾼다. 곳 하나만 코드로 감싼 것(`` `[s1/p5]` ``)은 곳이다. 없는 곳은 그 앞의 빈칸까지 뺀다.
    private static func placed(_ text: String, _ named: (String) -> String?) -> String {
        var out = ""
        func write(_ own: Substring) {
            var own = own
            while let found = own.firstMatch(of: place) {
                out += own[..<found.range.lowerBound]
                // AI는 주소를 앞말에 붙여 적기도 한다. 그대로 두면 "첫 문단1쪽"이 된다.
                if let name = named(String(found.1)) { out += (out.last?.isLetter == true || out.last?.isNumber == true ? " " : "") + name } else if out.last == " " { out.removeLast() }
                own = own[found.range.upperBound...]
            }
            out += own
        }
        for (own, inside) in pieces(text) {
            guard let inside else { write(own); continue }
            if inside.wholeMatch(of: place) != nil { write(inside) } else { out += own }
        }
        return out
    }

    /// 글을 코드와 코드가 아닌 것으로 가른다. 코드면 `inside`가 역따옴표를 뺀 안쪽이다. 역따옴표는 같은 수로 닫히고, 앞에 역사선이 있으면 글자다. 오는 중이라 닫히지 않은 코드 덩이는 끝까지다.
    private static func pieces(_ text: String) -> [(own: Substring, inside: Substring?)] {
        var (out, at, start): ([(Substring, Substring?)], String.Index, String.Index) = ([], text.startIndex, text.startIndex)
        func run(_ from: String.Index) -> Int { text[from...].prefix { $0 == "`" }.count }
        while at < text.endIndex {
            guard text[at] == "`" else {
                let step = text[at] == "\\" ? 2 : 1
                at = text.index(at, offsetBy: step, limitedBy: text.endIndex) ?? text.endIndex
                continue
            }
            let count = run(at)
            let open = text.index(at, offsetBy: count)
            var close = open
            while close < text.endIndex, !(text[close] == "`" && run(close) == count), count > 2 || text[close] != "\n" { close = text.index(close, offsetBy: max(1, run(close))) }
            let isClosed = close < text.endIndex && text[close] == "`"
            guard isClosed || count > 2 else { at = open; continue }
            if start < at { out.append((text[start..<at], nil)) }
            let end = isClosed ? text.index(close, offsetBy: count) : text.endIndex
            out.append((text[at..<end], text[open..<close]))
            (at, start) = (end, end)
        }
        if start < text.endIndex { out.append((text[start...], nil)) }
        return out
    }

    /// 마크다운이 기호로 읽을 글자를 글자로 둔다. macOS는 물결표 하나도 취소선으로 읽어 "10~20명, 30~40만 원"이 "1020명, 3040만 원"이 된다. 숫자 사이의 별표는 곱하기다.
    private static func tamed(_ text: String) -> String {
        pieces(text).map { own, inside in
            if inside != nil { return String(own) }
            let all = Array(own)
            return all.indices.map { at in
                let (letter, before, after) = (all[at], at > 0 ? all[at - 1] : " ", at + 1 < all.count ? all[at + 1] : " ")
                let isAlone = before != letter && after != letter && before != "\\"
                return isAlone && (letter == "~" || letter == "*" && before.isNumber && after.isNumber) ? "\\\(letter)" : String(letter)
            }.joined()
        }.joined()
    }

    func show(_ text: String) {
        guard text != source else { return }
        source = text
        render()
    }

    /// 문서가 바뀌면 쪽 번호가 달라질 수 있다.
    func render() {
        let text = Self.placed(source) { at in
            guard let name = named(at) else { return shown[at] }
            shown[at] = name
            return "[\(name)](doocom:\(at))"
        }
        let own = NSMutableAttributedString()
        for block in Block.read(text) {
            if own.length > 0 { own.append(NSAttributedString(string: "\n")) }
            own.append(Self.draw(block))
        }
        textStorage?.setAttributedString(own)
        tint()
        // 글을 갈면 커서가 끝으로 간다. 키보드로 들어오면 첫 곳부터여야 한다.
        setSelectedRange(NSRange(location: 0, length: 0))
        measure()
    }

    private func tint() {
        let whole = NSRange(location: 0, length: textStorage?.length ?? 0)
        if isQuiet { layoutManager?.addTemporaryAttribute(.foregroundColor, value: Palette.secondaryText, forCharacterRange: whole) } else { layoutManager?.removeTemporaryAttribute(.foregroundColor, forCharacterRange: whole) }
    }

    /// 답의 한 덩이. 좁은 판에서 읽을 것이라 제목은 크기 대신 굵기로만 가른다.
    enum Block: Equatable {
        case line(String), heading(String)
        /// 목록의 하나. `level`은 들여 쓴 깊이, `mark`는 점이나 번호다.
        case item(level: Int, mark: String, String)
        case quote(String), code(String), rule
        case table([[String]])

        static func read(_ text: String) -> [Block] {
            var (out, lines): ([Block], ArraySlice<Substring>) = ([], text.split(separator: "\n", omittingEmptySubsequences: false)[...])
            while let line = lines.popFirst() {
                let own = String(line)
                if own.trimmingPrefix(while: \.isWhitespace).hasPrefix("```") {
                    // 오는 중이라 아직 닫히지 않았으면 끝까지가 코드다.
                    let end = lines.firstIndex { $0.trimmingPrefix(while: \.isWhitespace).hasPrefix("```") } ?? lines.endIndex
                    out.append(.code(lines[..<end].joined(separator: "\n")))
                    lines = lines[min(end + 1, lines.endIndex)...]
                } else if let head = cells(line), let next = lines.first, cells(next)?.allSatisfy({ $0.wholeMatch(of: /:?-+:?/) != nil }) == true {
                    lines.removeFirst()
                    var rows = [head]
                    while let next = lines.first, let row = cells(next) {
                        rows.append(row)
                        lines.removeFirst()
                    }
                    out.append(.table(rows))
                } else if let head = own.firstMatch(of: /^#{1,6}\s+(.*)$/) {
                    out.append(.heading(String(head.1).replacing("**", with: "")))
                } else if own.wholeMatch(of: /\s*([-*_])(\s*\1){2,}\s*/) != nil {
                    out.append(.rule)
                } else if let item = own.firstMatch(of: /^(\s*)([-*+]|\d+[.)])\s+(.*)$/) {
                    out.append(.item(level: min(item.1.count / 2, 3), mark: item.2.first?.isNumber == true ? String(item.2) : "•", String(item.3)))
                } else if let quote = own.firstMatch(of: /^\s*>\s?(.*)$/) {
                    out.append(.quote(String(quote.1)))
                } else { out.append(.line(own)) }
            }
            // 덩이 사이의 빈 줄은 간격이 대신한다.
            return out.filter { $0 != .line("") }
        }

        /// 표의 한 줄. 칸 안의 `\|`는 글자다.
        private static func cells(_ line: Substring) -> [String]? {
            let own = line.trimmingCharacters(in: .whitespaces)
            guard own.count > 2, own.hasPrefix("|"), own.dropFirst().contains("|") else { return nil }
            let hole = "\u{10FFF0}"
            let inside = own.dropFirst().replacing("\\|", with: hole)
            return (inside.hasSuffix("|") ? inside.dropLast() : inside[...]).split(separator: "|", omittingEmptySubsequences: false).map { $0.trimmingCharacters(in: .whitespaces).replacing(hole, with: "|") }
        }
    }

    private static func style(indent: CGFloat = 0, hang: CGFloat = 0) -> NSMutableParagraphStyle {
        let own = NSMutableParagraphStyle()
        (own.lineSpacing, own.paragraphSpacing, own.lineBreakStrategy) = (4, 5, .hangulWordPriority)
        // 목록의 둘째 줄부터는 점의 뒤에서 시작한다.
        (own.firstLineHeadIndent, own.headIndent) = (indent, indent + hang)
        if hang > 0 { (own.tabStops, own.defaultTabInterval) = ([NSTextTab(textAlignment: .left, location: indent + hang)], hang) }
        return own
    }

    private static func draw(_ block: Block) -> NSAttributedString {
        switch block {
        case .line(let text): return inline(text, style())
        case .heading(let text): return inline(text, style(), weight: .semibold)
        case .item(let level, let mark, let text): return inline("\(mark)\t\(text)", style(indent: CGFloat(level) * 14, hang: mark.count > 2 ? 22 : 16))
        case .quote(let text): return inline(text, style(indent: 12), color: Palette.secondaryText)
        case .code(let text): return NSAttributedString(string: text, attributes: [.font: NSFont.monospacedSystemFont(ofSize: 11.5, weight: .regular), .foregroundColor: Palette.text, .paragraphStyle: style(indent: 8)])
        case .rule:
            // 폭을 다 쓰는 칸 하나짜리 표의 윗변이다. 글의 테두리는 글만큼만 그어진다.
            let (own, grid) = (style(), NSTextTable())
            grid.numberOfColumns = 1
            grid.setContentWidth(100, type: .percentageValueType)
            let cell = NSTextTableBlock(table: grid, startingRow: 0, rowSpan: 1, startingColumn: 0, columnSpan: 1)
            cell.setBorderColor(Palette.hairline)
            cell.setWidth(1, type: .absoluteValueType, for: .border, edge: .minY)
            cell.setWidth(6, type: .absoluteValueType, for: .margin, edge: .minY)
            own.textBlocks = [cell]
            return NSAttributedString(string: "\u{200B}", attributes: [.font: NSFont.systemFont(ofSize: 2), .paragraphStyle: own])
        case .table(let rows): return table(rows)
        }
    }

    /// 칸의 폭은 글의 길이에 맞춰 저절로 나뉜다. 좁은 판이라 글을 조금 작게 한다.
    private static func table(_ rows: [[String]]) -> NSAttributedString {
        let (own, grid) = (NSMutableAttributedString(), NSTextTable())
        (grid.numberOfColumns, grid.layoutAlgorithm, grid.collapsesBorders, grid.hidesEmptyCells) = (rows.map(\.count).max() ?? 1, .automaticLayoutAlgorithm, true, false)
        grid.setContentWidth(100, type: .percentageValueType)
        for (row, cells) in rows.enumerated() {
            for column in 0..<grid.numberOfColumns {
                let cell = NSTextTableBlock(table: grid, startingRow: row, rowSpan: 1, startingColumn: column, columnSpan: 1)
                cell.setBorderColor(Palette.hairline)
                cell.setWidth(1, type: .absoluteValueType, for: .border)
                cell.setWidth(5, type: .absoluteValueType, for: .padding)
                if row == 0 { cell.backgroundColor = Palette.hover }
                let look = NSMutableParagraphStyle()
                let text = cells.indices.contains(column) ? cells[column] : ""
                (look.textBlocks, look.lineBreakStrategy, look.lineSpacing) = ([cell], .hangulWordPriority, 2)
                // 숫자는 자리를 맞춰 읽는다.
                if row > 0, text.wholeMatch(of: /[-△▲]?[\d,.]+\s?[%원건명억만천조개일]*/) != nil { look.alignment = .right }
                let told = NSMutableAttributedString(attributedString: inline(text, look, weight: row == 0 ? .semibold : .regular, size: 12))
                // 칸 하나가 문단 하나라 줄바꿈으로 끝나야 한다.
                told.append(NSAttributedString(string: "\n", attributes: [.font: NSFont.systemFont(ofSize: 12), .paragraphStyle: look]))
                own.append(told)
            }
        }
        // 뒤에 이어지는 글이 스스로 줄을 바꾼다.
        own.append(NSAttributedString(string: "\u{200B}", attributes: [.font: NSFont.systemFont(ofSize: 2), .paragraphStyle: style()]))
        return own
    }

    /// 줄 안의 굵게, 기울임, 코드, 문서의 곳
    private static func inline(_ text: String, _ style: NSParagraphStyle, color: NSColor = Palette.text, weight: NSFont.Weight = .regular, size: CGFloat = Typeface.reading.pointSize) -> NSAttributedString {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace, failurePolicy: .returnPartiallyParsedIfPossible)
        let own = NSMutableAttributedString((try? AttributedString(markdown: tamed(text.replacing(/<br\s*\/?>/, with: "\u{2028}")), options: options)) ?? AttributedString(text))
        own.enumerateAttributes(in: NSRange(location: 0, length: own.length)) { attributes, range, _ in
            let intent = (attributes[.inlinePresentationIntent] as? NSNumber).map { InlinePresentationIntent(rawValue: $0.uintValue) } ?? []
            let font = intent.contains(.code) ? NSFont.monospacedSystemFont(ofSize: size - 1, weight: weight) : NSFont.systemFont(ofSize: size, weight: intent.contains(.stronglyEmphasized) ? .semibold : weight)
            var new: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color, .paragraphStyle: style]
            // 바깥 링크는 문서에 숨은 지시가 만든 것일 수 있어 누를 수 없는 글로 둔다.
            if let link = attributes[.link] as? URL, link.scheme == "doocom" { (new[.link], new[.underlineStyle], new[.underlineColor]) = (link, NSUnderlineStyle.single.rawValue, Palette.secondaryText) }
            if intent.contains(.strikethrough) { new[.strikethroughStyle] = NSUnderlineStyle.single.rawValue }
            own.setAttributes(new, range: range)
        }
        return own
    }

    override func layout() {
        super.layout()
        if bounds.width != width { measure() }
    }

    private func measure() {
        width = bounds.width
        textContainer?.size = CGSize(width: max(width, 40), height: .greatestFiniteMagnitude)
        invalidateIntrinsicContentSize()
    }

    override var intrinsicContentSize: NSSize {
        guard let layoutManager, let textContainer else { return .zero }
        layoutManager.ensureLayout(for: textContainer)
        return NSSize(width: NSView.noIntrinsicMetric, height: layoutManager.usedRect(for: textContainer).height.rounded(.up))
    }

    // MARK: 키보드. Tab은 답 속의 곳들을 차례로 고르고, Return이 그곳으로 간다.

    private var links: [(range: NSRange, place: String)] {
        var out: [(NSRange, String)] = []
        textStorage?.enumerateAttribute(.link, in: NSRange(location: 0, length: textStorage?.length ?? 0)) { value, range, _ in
            if let place = (value as? URL)?.absoluteString.wholeMatch(of: /doocom:(.+)/) { out.append((range, String(place.1))) }
        }
        return out
    }

    private func choose(_ link: (range: NSRange, place: String)) {
        setSelectedRange(link.range)
        scrollRangeToVisible(link.range)
        Announcer.say("\((string as NSString).substring(with: link.range))로 가는 링크", from: self)
    }

    override func becomeFirstResponder() -> Bool {
        let took = super.becomeFirstResponder()
        // 마우스로 글을 고르려는 것이면 두고, Tab으로 들어왔으면 첫 곳을 고른다.
        if took, let event = NSApplication.shared.currentEvent, event.type == .keyDown, event.keyCode == 0x30 {
            (event.modifierFlags.contains(.shift) ? links.last : links.first).map(choose)
        }
        return took
    }

    override func keyDown(with event: NSEvent) {
        let now = selectedRange()
        switch event.keyCode {
        case 0x30:
            let isBack = event.modifierFlags.contains(.shift)
            let next = isBack ? links.last { NSMaxRange($0.range) <= now.location } : links.first { $0.range.location >= NSMaxRange(now) && $0.range.location != now.location }
            if let next { choose(next) } else if isBack { window?.selectPreviousKeyView(nil) } else { window?.selectNextKeyView(nil) }
        case 0x24, 0x4C, 0x31:
            guard let own = links.first(where: { NSEqualRanges($0.range, now) }) else { return super.keyDown(with: event) }
            onPlace(own.place)
        default: super.keyDown(with: event)
        }
    }

    func textView(_ textView: NSTextView, clickedOnLink link: Any, at charIndex: Int) -> Bool {
        if let place = (link as? URL)?.absoluteString.wholeMatch(of: /doocom:(.+)/) { onPlace(String(place.1)) }
        return true
    }
}
