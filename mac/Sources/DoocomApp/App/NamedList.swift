import AppKit
import DesignSystem

/// 이름을 쳐서 찾고, Return이나 두 번 눌러 여는 목록. 홈의 문서들과 템플릿 갤러리가 함께 쓴다.
///
/// 글쇠를 표보다 먼저 본다. 표의 이름 찾기는 입력기를 거치지 않은 한글 낱자를 모른다.
@MainActor
final class NamedList: NSTableView {
    /// 줄마다의 이름. 고를 수 없는 줄은 비운다.
    var names: [String] = []
    var onPick: (Int) -> Void = { _ in }
    /// 여럿을 고를 수 있는 목록은 이것으로 한 번에 받는다.
    var onPickAll: ((IndexSet) -> Void)?
    /// 목록보다 먼저 글쇠를 볼 곳. 썼으면 참을 준다.
    var onKey: (NSEvent) -> Bool = { _ in false }
    /// 이름을 잇달아 친 것
    private var typed = ""

    init() {
        super.init(frame: .zero)
        addTableColumn(NSTableColumn(identifier: .init("only")))
        (headerView, rowHeight, backgroundColor, style, intercellSpacing) = (nil, 64, .clear, .plain, .zero)
        (target, doubleAction) = (self, #selector(doubleClicked))
        // 빈 곳을 눌러 고른 것이 없어지면 Return과 시작 단추가 말없이 듣지 않는다.
        allowsEmptySelection = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func inScroll() -> NSScrollView {
        let scroll = NSScrollView()
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (self, true, false, true)
        return scroll
    }

    func pickSelected() {
        guard names.indices.contains(selectedRow) else { return }
        if let onPickAll { onPickAll(selectedRowIndexes) } else { onPick(selectedRow) }
    }

    /// 머리글이나 빈 곳을 두 번 누른 것은 여는 것이 아니다.
    @objc private func doubleClicked() { if clickedRow >= 0 { pickSelected() } }

    override func keyDown(with event: NSEvent) { if !onKey(event), !handle(event) { super.keyDown(with: event) } }

    private func handle(_ event: NSEvent) -> Bool {
        if event.keyCode == 0x24 || event.keyCode == 0x4C {
            pickSelected()
            return true
        }
        guard event.modifierFlags.isDisjoint(with: [.command, .control, .option]), let text = event.characters, let scalar = text.unicodeScalars.first, scalar.value > 0x20, scalar.value != 0x7F, !(0xF700...0xF8FF).contains(scalar.value) else { return false }
        typed += text
        // 이어 친 것과 맞는 이름이 없으면 고른 것을 그대로 둔다.
        if let row = Hangul.first(typed: typed, in: names) {
            selectRowIndexes([row], byExtendingSelection: false)
            scrollRowToVisible(row)
        }
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(forgetTyped), object: nil)
        perform(#selector(forgetTyped), with: nil, afterDelay: 1, inModes: [.common])
        return true
    }

    @objc private func forgetTyped() { typed = "" }

    // MARK: 줄의 모습

    /// 첫 쪽의 그림이 놓이는 자리
    static let picture = CGSize(width: 38, height: 52)

    /// 첫 쪽의 그림, 이름, 작은 글. 그림이 아직 없으면 문서 표시를 보이고, 돌려준 뷰에 나중에 넣는다.
    static func line(_ name: String, _ detail: String, picture: NSImage?, trailing: [NSView] = []) -> (NSStackView, NSImageView) {
        let icon = NSImageView(image: picture ?? Icon.symbol("doc.text").image(points: 22))
        icon.contentTintColor = Palette.secondaryText
        icon.imageScaling = .scaleProportionallyDown
        icon.setAccessibilityElement(false)
        icon.fixed(width: Self.picture.width, height: Self.picture.height)
        let labels = [Label(name), Label(detail, Typeface.label, Palette.secondaryText)]
        for label in labels { label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal) }
        let names = DesignSystem.column(labels, spacing: Space.tiny)
        names.setHuggingPriority(.required, for: .vertical)
        let line = DesignSystem.row([icon, names, spacer()] + trailing, spacing: 8)
        line.edgeInsets = NSEdgeInsets(top: 0, left: 16, bottom: 0, right: 16)
        return (line, icon)
    }
}
