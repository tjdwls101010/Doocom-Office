import AppKit
import DesignSystem
import DoocomKit

/// 본문 찾기. 치는 동안 찾은 곳이 앞뒤 글과 함께 나온다.
@MainActor
final class FindPane: NSView {
    private weak var source: SidebarSource?
    private(set) var query = FindQuery()
    private(set) var matches: [Match] = []
    /// 찾은 곳의 수 대신 보일 말
    private var trouble: String? = ""
    private let list: MatchList
    private let count = Label("", Typeface.label, Palette.secondaryText)
    private(set) lazy var box = TextBox("본문에서 찾을 말", placeholder: "본문에서 찾기", icon: .symbol("magnifyingglass")) { [weak self] in
        self?.query.text = $0
        self?.search()
    }

    init(source: SidebarSource) {
        self.source = source
        list = MatchList()
        super.init(frame: .zero)
        box.onKey = { [weak self] selector in
            if selector == #selector(NSResponder.cancelOperation(_:)) {
                self?.source?.returnToDocument()
                return true
            }
            guard selector == #selector(NSResponder.insertNewline(_:)) else { return false }
            self?.step(NSEvent.modifierFlags.contains(.shift) ? -1 : 1)
            return true
        }
        list.onPick = { [weak self] in
            guard let self, self.matches.indices.contains($0) else { return }
            self.source?.go(to: self.matches[$0].from, self.matches[$0].to)
            self.mark()
            self.source?.returnToDocument()
        }
        let option = { (title: String, key: WritableKeyPath<FindQuery, Bool>) -> CheckBox in
            CheckBox(title) { [weak self] in
                self?.query[keyPath: key] = $0
                self?.search()
            }
        }
        let options = column([option("대소문자 구별", \.matchesCase), option("온전한 낱말만", \.wholeWord), option("정규식", \.usesPattern)], spacing: 5)
        let previous = ToolButton("이전 찾기", icon: .symbol("chevron.up")) { [weak self] _ in self?.step(-1) }
        let next = ToolButton("다음 찾기", icon: .symbol("chevron.down")) { [weak self] _ in self?.step(1) }
        for button in [previous, next] { button.toolTip = button.title }
        let head = column([box, options, row([count, spacer(), previous, next], spacing: 2)], spacing: Space.small)
        for view in [head, list] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        for view in [head.arrangedSubviews[0], head.arrangedSubviews[2]] { view.widthAnchor.constraint(equalTo: head.widthAnchor).isActive = true }
        NSLayoutConstraint.activate([
            head.topAnchor.constraint(equalTo: topAnchor), head.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.medium),
            head.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.medium), list.topAnchor.constraint(equalTo: head.bottomAnchor, constant: Space.tiny),
            list.leadingAnchor.constraint(equalTo: leadingAnchor), list.trailingAnchor.constraint(equalTo: trailingAnchor), list.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 고른 글을 찾을 말로 넣고 시작할 때 쓴다.
    func start(with text: String?) {
        if let text, !text.isEmpty {
            (box.text, query.text) = (text, text)
            search()
        }
        window?.makeFirstResponder(box.input)
        box.input.selectText(nil)
    }

    /// 문서가 바뀌면 찾은 곳의 주소가 어긋나므로 그때도 다시 찾는다.
    func search() {
        let before = matches
        var problem: String?
        do { matches = query.text.isEmpty ? [] : try source?.find(query) ?? [] } catch { (matches, problem) = ([], error.localizedDescription) }
        trouble = problem == nil ? query.text.isEmpty ? "" : matches.isEmpty ? "찾는 말이 없습니다" : nil : "정규식이 맞지 않습니다"
        count.toolTip = problem
        if matches != before { list.show(matches) }
        mark()
    }

    /// 커서의 다음이나 이전 것으로 간다. 끝에 닿으면 처음으로 돌아간다. 다른 장을 보는 동안에는 찾은 곳들이 낡았을 수 있어 늘 지금 문서에서 다시 찾는다.
    func step(_ by: Int) {
        search()
        guard !matches.isEmpty, (try? source?.findNext(query, backward: by < 0)) == true else { return NSSound.beep() }
        mark()
    }

    /// 고른 글이 찾은 곳 가운데 하나면 몇 번째인지 적고 목록에서도 고른다.
    func mark() {
        let here = source?.selected
        let index = matches.firstIndex { $0.from == here?.from && $0.to == here?.to }
        count.stringValue = trouble ?? (index.map { "\($0 + 1) / \(matches.count)곳" } ?? "\(matches.count)곳")
        list.select(index)
    }
}

/// 찾은 곳의 목록
@MainActor
final class MatchList: SidebarList {
    private var matches: [Match] = []
    var onPick: (Int) -> Void = { _ in }

    init() { super.init("찾은 곳") }

    func show(_ matches: [Match]) {
        self.matches = matches
        table.reloadData()
        explain(nil)
    }

    func select(_ index: Int?) {
        guard let index else { return table.deselectAll(nil) }
        guard table.selectedRow != index else { return }
        table.selectRowIndexes([index], byExtendingSelection: false)
        table.scrollRowToVisible(index)
    }

    override var count: Int { matches.count }
    override func rowHeight(_ index: Int) -> CGFloat { 50 }
    override func pick(_ index: Int) { onPick(index) }

    /// 엔진은 찾은 곳의 앞뒤를 스무 글자까지 준다. 다 찼으면 뒤가 더 있는 것으로 본다.
    private static let around = 20

    override func cell(_ index: Int) -> NSView {
        let match = matches[index]
        let text = NSMutableAttributedString(string: (match.before.count > 12 ? "…" : "") + match.before.suffix(12), attributes: [.font: Typeface.body, .foregroundColor: Palette.secondaryText])
        text.append(NSAttributedString(string: match.text, attributes: [.font: Typeface.strong, .foregroundColor: Palette.text]))
        text.append(NSAttributedString(string: match.after + (match.after.count >= Self.around ? "…" : ""), attributes: [.font: Typeface.body, .foregroundColor: Palette.secondaryText]))
        let line = Label("", Typeface.body, wraps: true)
        line.attributedStringValue = text
        line.maximumNumberOfLines = 2
        line.cell?.truncatesLastVisibleLine = true
        line.preferredMaxLayoutWidth = SidebarView.width - 62
        let holder = row([line, spacer(), Label(match.page.map { "\($0)" } ?? "", Typeface.digits, Palette.secondaryText)], align: .top)
        holder.edgeInsets = NSEdgeInsets(top: 8, left: 18, bottom: 6, right: 18)
        return holder
    }
}
