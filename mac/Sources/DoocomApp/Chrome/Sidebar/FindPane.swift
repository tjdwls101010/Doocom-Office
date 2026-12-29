import AppKit
import DesignSystem
import DoocomKit

/// 본문 찾기와 바꾸기. 치는 동안 찾은 곳이 앞뒤 글과 함께 나온다.
@MainActor
final class FindPane: NSView {
    private weak var source: SidebarSource?
    private(set) var query = FindQuery()
    private var found = Matches()
    /// `found`를 셀 때 고른 것
    private var counted: (from: String, to: String)?
    /// 목록에 보이는 것들. 흔한 글자 하나는 수만 곳에 있어 앞의 것만이다.
    var matches: [Match] { found.found }
    private static let most = 500
    /// 찾은 곳의 수 대신 보일 말
    private var trouble: String? = ""
    private let list: MatchList
    private let count = Label("", Typeface.label, Palette.secondaryText)
    private(set) lazy var box = TextBox("본문에서 찾을 말", placeholder: "본문에서 찾기", icon: .symbol("magnifyingglass")) { [weak self] in
        self?.query.text = $0
        self?.told = nil
        self?.typed()
    }
    /// 바꾼 뒤에 한 말. 찾을 말이나 바꿀 말을 고치면 지운다.
    private var told: String? { didSet { showTold() } }
    private var toldAt = ""
    private let outcome = Label("", Typeface.label, Palette.secondaryText, wraps: true)
    private(set) lazy var replacementBox = TextBox("바꿀 말", placeholder: "바꿀 말(비우면 지우기)") { [weak self] _ in
        self?.told = nil
        self?.name()
    }
    private lazy var toggle = ToolButton("바꾸기", icon: .symbol("arrow.left.arrow.right"), look: .named, isToggle: true) { [weak self] _ in self.map { $0.isReplacing.toggle() } }
    private lazy var onlySelected = CheckBox("선택 부분에서만") { [weak self] _ in self?.told = nil }
    private lazy var one = PushButton("바꾸고 다음") { [weak self] in self?.replace { try $0.replaceOne($1) } }
    private lazy var every = PushButton("모두 바꾸기") { [weak self] in self?.replace { try $0.replaceAll($1) } }
    private lazy var shape = ToolButton("모양으로 찾아 바꾸기…", icon: nil, look: .menu) { [weak self] _ in self?.source?.openReplaceDialog() }
    private lazy var replacing = column([replacementBox, onlySelected, row([one, every], spacing: Space.small), shape, outcome], spacing: Space.small)
    private lazy var pattern = CheckBox("정규식") { [weak self] in
        self?.query.usesPattern = $0
        self?.search()
    }
    /// 바꿀 말과 단추들을 펼쳤는가
    var isReplacing = false {
        didSet {
            replacing.isHidden = !isReplacing
            toggle.show(isReplacing ? .on : .off)
            showTold()
        }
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
        // 바꿀 말의 Return도 다음 찾기다. 문서를 바꾸는 단추에는 키를 주지 않는다.
        replacementBox.onKey = { [weak self] in self?.box.onKey?($0) ?? false }
        for button in [toggle, shape] { button.takesFocus = true }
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
        let options = column([option("대소문자 구별", \.matchesCase), option("온전한 낱말만", \.wholeWord), pattern], spacing: Space.tiny)
        let previous = ToolButton("이전 찾기", icon: .symbol("chevron.up")) { [weak self] _ in self?.step(-1) }
        let next = ToolButton("다음 찾기", icon: .symbol("chevron.down")) { [weak self] _ in self?.step(1) }
        for button in [previous, next] { button.toolTip = button.title }
        let ways = row([toggle, spacer(), previous, next], spacing: 2)
        let head = column([box, options, ways, replacing, count], spacing: Space.small)
        for view in [head, list] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        for view in [box, ways, replacing, count] as [NSView] { view.widthAnchor.constraint(equalTo: head.widthAnchor).isActive = true }
        for view in [replacementBox, outcome] as [NSView] { view.widthAnchor.constraint(equalTo: replacing.widthAnchor).isActive = true }
        NSLayoutConstraint.activate([
            head.topAnchor.constraint(equalTo: topAnchor), head.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.medium),
            head.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.medium), list.topAnchor.constraint(equalTo: head.bottomAnchor, constant: Space.tiny),
            list.leadingAnchor.constraint(equalTo: leadingAnchor), list.trailingAnchor.constraint(equalTo: trailingAnchor), list.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        // `init` 안에서는 `didSet`이 돌지 않는다.
        (replacing.isHidden, outcome.isHidden) = (true, true)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 고른 글을 찾을 말로 넣고 시작할 때 쓴다.
    func start(with text: String?) {
        if let text, !text.isEmpty { use(text) } else { takeShared() }
        window?.makeFirstResponder(box.input)
        box.input.selectText(nil)
    }

    /// `text`를 찾을 말로 삼는다. 고른 글 그대로여야 하므로 정규식은 끈다.
    func use(_ text: String) {
        take(text)
        share(text)
        search()
    }

    /// 목록에서 ⎋를 누르면 여기로 온다. 받지 않으면 AppKit에는 이것을 받을 곳이 없어 앱이 죽는다.
    override func cancelOperation(_ sender: Any?) { source?.returnToDocument() }

    // MARK: 다른 앱과 나누는 찾을 말

    /// Mac의 앱들은 찾을 말을 하나의 클립보드로 나눈다. 앱이 켜질 때 그것으로 바꾼다. 시험이 이 Mac의 것을 건드리지 않게 처음에는 우리만의 것이다.
    static var shared = NSPasteboard.withUniqueName()
    /// 마지막으로 읽거나 쓴 때. 그 뒤로 다른 앱이 바꿨을 때만 받는다.
    private var seen = -1

    /// 다른 앱에서 찾던 말이 있으면 이어받는다.
    private func takeShared() {
        guard Self.shared.changeCount != seen else { return }
        seen = Self.shared.changeCount
        guard let text = Self.shared.string(forType: .string), !text.isEmpty, text.count < 200, !text.contains(where: \.isNewline), text != query.text else { return }
        take(text)
        search()
    }

    /// 글 그대로 찾을 말이다. 정규식으로 읽으면 "(주)"의 괄호가 묶음이 된다.
    private func take(_ text: String) {
        (box.text, query.text) = (text, text)
        guard query.usesPattern else { return }
        query.usesPattern = false
        pattern.show(false)
    }

    private func share(_ text: String) {
        guard !text.isEmpty, Self.shared.string(forType: .string) != text else { return }
        Self.shared.clearContents()
        Self.shared.setString(text, forType: .string)
        seen = Self.shared.changeCount
    }

    /// 바꾸기까지 펼치고, 찾을 말이 있으면 바꿀 말에 초점을 둔다.
    func startReplacing(with text: String?) {
        isReplacing = true
        start(with: text)
        guard !query.text.isEmpty else { return }
        window?.makeFirstResponder(replacementBox.input)
        replacementBox.input.selectText(nil)
    }

    // MARK: 찾기

    /// 마지막으로 찾는 데 걸린 시간
    private var took = Duration.zero

    /// 글자마다 찾는다. 긴 문서라 찾는 데 오래 걸리면 손이 잠깐 쉴 때 한 번만 찾는다.
    private func typed() {
        // 방금 친 말이 다른 앱에서 찾던 말보다 새것이다.
        seen = Self.shared.changeCount
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(searchTyped), object: nil)
        if took < .milliseconds(12) { search() } else { perform(#selector(searchTyped), with: nil, afterDelay: 0.2, inModes: [.common]) }
    }

    @objc private func searchTyped() { search() }

    /// 문서가 바뀌면 찾은 곳의 주소가 어긋나므로 그때도 다시 찾는다.
    func search() {
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(searchTyped), object: nil)
        // 바꾼 것을 되돌리거나 더 고쳤으면 앞의 결과는 지금 문서의 말이 아니다.
        if told != nil, source?.version != toldAt { told = nil }
        let before = matches
        var problem: String?
        took = ContinuousClock().measure {
            do { found = query.text.isEmpty ? Matches() : try source?.matches(query, limit: Self.most) ?? Matches() } catch { (found, problem) = (Matches(), error.localizedDescription) }
        }
        // 방금 모두 바꿨으면 없는 것이 당연하다.
        let isSilent = query.text.isEmpty || told != nil && found.total == 0
        trouble = problem != nil ? "정규식이 맞지 않습니다" : isSilent ? "" : found.total == 0 ? "검색 결과가 없습니다" : nil
        count.toolTip = problem
        if matches != before { list.show(matches) }
        counted = source?.selected
        mark(found.here)
        name()
        // 치는 동안 글자마다 말하면 친 글자를 읽는 소리를 끊는다. 손이 쉬면 한 번 말한다.
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(tellCount), object: nil)
        if !query.text.isEmpty { perform(#selector(tellCount), with: nil, afterDelay: 0.6, inModes: [.common]) }
    }

    /// 몇 곳이고 지금이 몇 번째인지. 숨어 있는 동안 문서가 바뀌어 다시 센 것은 말하지 않는다.
    @objc func tellCount() { if !isHiddenOrHasHiddenAncestor { Announcer.say(count.stringValue, from: self) } }

    /// 커서의 다음이나 이전 것으로 간다. 끝에 닿으면 처음으로 돌아간다. 다른 장을 보는 동안에는 찾은 곳들이 낡았을 수 있어 늘 지금 문서에서 다시 찾는다.
    func step(_ by: Int) {
        takeShared()
        share(query.text)
        guard !query.text.isEmpty, (try? source?.findNext(query, backward: by < 0)) == true else {
            search()
            return NSSound.beep()
        }
        search()
    }

    /// 고른 글이 찾은 곳 가운데 하나면 몇 번째인지 적고 목록에서도 고른다.
    func mark() {
        let here = source?.selected
        // 고른 것이 셀 때 그대로면 엔진이 센 것을 쓴다. 목록에는 앞의 것만 있어, 뒤의 것은 여기서 찾지 못한다.
        if let here, let counted, counted == here { return mark(found.here) }
        mark(matches.firstIndex { $0.from == here?.from && $0.to == here?.to })
    }

    private func mark(_ index: Int?) {
        let rest = found.total > matches.count ? " · 목록에는 앞의 \(matches.count)곳" : ""
        count.stringValue = trouble ?? (index.map { "\($0 + 1) / \(found.total)곳" } ?? "\(found.total)곳") + rest
        list.select(index.flatMap { matches.indices.contains($0) ? $0 : nil })
    }

    // MARK: 바꾸기

    var replacement: Replacement { Replacement(find: query.json, text: replacementBox.text, isInSelection: onlySelected.state == .on) }

    /// 바꿀 말이 비면 지우는 것이므로 단추의 이름이 그렇게 말한다. 고칠 수 없는 때에는 끈다.
    private func name() {
        let titles = replacement.titles
        for (button, title) in [(one, titles.one), (every, titles.every)] {
            button.title = title
            button.isEnabled = source?.canReplace == true && !query.text.isEmpty
        }
    }

    private func showTold() {
        outcome.stringValue = told ?? ""
        outcome.isHidden = told == nil
    }

    private func replace(_ work: (SidebarSource, Replacement) throws -> String?) {
        guard let source else { return }
        told = nil
        do { told = try work(source, replacement) } catch {
            NSSound.beep()
            told = error.localizedDescription
        }
        toldAt = source.version
        search()
    }

    func update() { name() }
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
    override func rowHeight(_ index: Int) -> CGFloat { matches[index].cell == nil ? 52 : 68 }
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
        line.preferredMaxLayoutWidth = SidebarView.width - 58
        // 표의 칸은 "완료"처럼 짧아 앞뒤의 글이 없다. 무엇에 대한 칸인지로 가려낸다.
        let place = match.cell.map { Label($0.short, Typeface.label, Palette.secondaryText) }
        place?.toolTip = match.cell?.short
        place?.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let words = column([line, place].compactMap { $0 }, spacing: 2)
        let holder = row([words, spacer(), Label(match.page.map { "\($0)" } ?? "", Typeface.digits, Palette.secondaryText)], align: .top)
        holder.edgeInsets = NSEdgeInsets(top: Space.small, left: Space.large, bottom: Space.small, right: Space.large)
        return holder
    }
}
