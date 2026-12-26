import AppKit
import DesignSystem

/// 읽는 글. 고르고 복사할 수 있고, 문서의 곳을 가리키는 말은 누를 수 있다.
@MainActor
final class Prose: NSTextView, NSTextViewDelegate {
    /// 답에 적힌 곳을 화면에 보일 말로. 없는 곳이면 `nil`이고, 그러면 적히지 않은 것처럼 뺀다.
    var named: (String) -> String? = { _ in nil }
    var onPlace: (String) -> Void = { _ in }
    private(set) var source = ""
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
    static func settled(_ text: String, _ page: (String) -> Int?) -> String { text.replacing(place) { found in page(String(found.1)).map { "\($0)쪽" } ?? "" } }

    func show(_ text: String) {
        guard text != source else { return }
        source = text
        render()
    }

    /// 문서가 바뀌면 쪽 번호가 달라질 수 있다.
    func render() {
        var text = source.replacing(Self.place) { found in named(String(found.1)).map { "[\($0)](doocom:\(found.1))" } ?? "" }
        // 제목은 굵은 줄로, 목록은 점으로 보인다. 좁은 판에서 큰 제목과 표는 읽기 어렵다.
        text = text.split(separator: "\n", omittingEmptySubsequences: false).map { line in
            let line = String(line)
            if let head = line.firstMatch(of: /^#{1,6}\s+(.*)$/) { return "**\(head.1.replacing("**", with: ""))**" }
            if let item = line.firstMatch(of: /^(\s*)[-*]\s+(.*)$/) { return "\(item.1)•\t\(item.2)" }
            if let item = line.firstMatch(of: /^(\s*)(\d+)\.\s+(.*)$/) { return "\(item.1)\(item.2).\t\(item.3)" }
            return line
        }.joined(separator: "\n")
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace, failurePolicy: .returnPartiallyParsedIfPossible)
        let own = NSMutableAttributedString((try? AttributedString(markdown: text, options: options)) ?? AttributedString(text))
        let all = NSRange(location: 0, length: own.length)
        own.enumerateAttributes(in: all) { attributes, range, _ in
            let intent = (attributes[.inlinePresentationIntent] as? NSNumber).map { InlinePresentationIntent(rawValue: $0.uintValue) } ?? []
            var new: [NSAttributedString.Key: Any] = [.font: intent.contains(.stronglyEmphasized) ? NSFont.systemFont(ofSize: Typeface.reading.pointSize, weight: .semibold) : intent.contains(.code) ? NSFont.monospacedSystemFont(ofSize: 12, weight: .regular) : Typeface.reading, .foregroundColor: Palette.text]
            // 바깥 링크는 문서에 숨은 지시가 만든 것일 수 있어 누를 수 없는 글로 둔다.
            if let link = attributes[.link] as? URL, link.scheme == "doocom" { (new[.link], new[.underlineStyle], new[.underlineColor]) = (link, NSUnderlineStyle.single.rawValue, Palette.secondaryText) }
            own.setAttributes(new, range: range)
        }
        let body = own.string as NSString
        body.enumerateSubstrings(in: all, options: [.byParagraphs, .substringNotRequired]) { _, range, _, _ in
            let style = NSMutableParagraphStyle()
            (style.lineSpacing, style.paragraphSpacing, style.lineBreakStrategy) = (4, 5, .hangulWordPriority)
            // 목록의 둘째 줄부터는 점의 뒤에서 시작한다.
            if body.substring(with: range).contains("\t") { (style.tabStops, style.headIndent, style.defaultTabInterval) = ([NSTextTab(textAlignment: .left, location: 16)], 16, 16) }
            own.addAttribute(.paragraphStyle, value: style, range: range)
        }
        textStorage?.setAttributedString(own)
        // 글을 갈면 커서가 끝으로 간다. 키보드로 들어오면 첫 곳부터여야 한다.
        setSelectedRange(NSRange(location: 0, length: 0))
        measure()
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
