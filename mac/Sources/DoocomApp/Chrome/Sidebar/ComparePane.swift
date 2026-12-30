import AppKit
import DesignSystem
import DoocomKit

/// 비교하는 동안 기록의 자리에 있는, 바뀐 곳의 목록. 줄마다 무엇이 무엇으로 바뀌었는지가 늘 보인다. 고르면 본문이 그리로 가고, 바뀐 글이 모두 펼쳐지며 '이 변경만 되돌리기'가 나온다.
@MainActor
final class ComparePane: SidebarList {
    private(set) var spots: [ReviewSpot] = []
    private(set) var opened: UInt64?
    /// 무엇과 견주는가. 목록의 첫 줄이 `−`와 `+`가 어느 문서인지 말한다.
    struct Subject: Equatable {
        /// 견주는 문서를 부르는 말: '회신.hwpx', '오후 2:20 저장 시점'
        var name: String
        /// 다른 파일의 글을 이 문서로 가져오지는 않는다.
        var isFile: Bool
        /// 문서 전체에 대해 덧붙일 말
        var note: String?
    }
    private(set) var subject: Subject?
    private var isFile: Bool { subject?.isFile == true }
    private func spot(_ row: Int) -> ReviewSpot? { spots.indices.contains(row - 1) ? spots[row - 1] : nil }
    var onOpen: (ReviewSpot) -> Void = { _ in }
    var onRevert: (ReviewSpot) -> Void = { _ in }
    var onReturn: () -> Void = {}
    /// 폭이 바뀌면 다시 재는, 펼친 줄의 높이
    private var measured: (width: CGFloat, height: CGFloat)?
    /// 마지막으로 높이를 센 폭
    private var laidOut: CGFloat?
    /// 고른 줄의 둥근 바탕 안에 들어가는 만큼
    private static let side: CGFloat = 12

    init() {
        super.init("바뀐 곳", table: HoldingTable())
        // 펼친 줄이 목록을 넘치게 해 막대가 생기거나, 막대를 늘 보이게 바꾸면 안쪽의 폭만 줄어든다.
        table.enclosingScrollView.map {
            $0.contentView.postsFrameChangedNotifications = true
            NotificationCenter.default.addObserver(self, selector: #selector(remeasure), name: NSView.frameDidChangeNotification, object: $0.contentView)
        }
    }

    @objc private func remeasure() {
        guard let old = laidOut, old != width, !spots.isEmpty else { return }
        (laidOut, measured) = (width, nil)
        let at = spots.firstIndex { $0.id == opened }
        // 재는 중에 부르면 목록이 저를 다시 부른다.
        RunLoop.main.perform(inModes: [.common]) { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.table.numberOfRows > 0 else { return }
                NSAnimationContext.runAnimationGroup { context in
                    context.duration = 0
                    self.table.noteHeightOfRows(withIndexesChanged: IndexSet([0] + (at.map { [$0 + 1] } ?? []).filter { $0 < self.table.numberOfRows }))
                }
            }
        }
    }

    /// `report`가 없으면 아직 세지 못했거나 비교를 끝냈다.
    func show(_ report: Comparison?, opened: UInt64?, against name: String, isFile: Bool) {
        let now = report?.spots ?? []
        let skipped = (report?.skipped).flatMap { $0 == 0 ? nil : "눈에 보이지 않는 차이 \($0.formatted())개는 제외했습니다." }
        let subject = report.map { Subject(name: name, isFile: isFile, note: [$0.isUnrelated ? "같은 글이 거의 없는 서로 다른 문서입니다." : nil, skipped].compactMap { $0 }.joined(separator: " ")) }
        explain(report != nil && now.isEmpty ? ["바뀐 곳이 없습니다.", skipped].compactMap { $0 }.joined(separator: "\n\n") : nil)
        guard now != spots || opened != self.opened || subject != self.subject else { return }
        let before = self.opened.flatMap { id in spots.firstIndex { $0.id == id } }.map { $0 + 1 }
        let isSameList = now == spots && subject == self.subject
        (spots, self.opened, measured, self.subject) = (now, opened, nil, subject)
        let after = opened.flatMap { id in spots.firstIndex { $0.id == id } }.map { $0 + 1 }
        // 줄을 새로 만들면 그 안의 단추에 있던 초점은 갈 데가 없다. 목록에 돌려주어야 화살표와 ⎋가 이어서 듣는다.
        let hadFocus = FocusOrder.holds(self, in: window)
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0
            if isSameList {
                let changed = IndexSet([before, after].compactMap { $0 })
                table.reloadData(forRowIndexes: changed, columnIndexes: [0])
                table.noteHeightOfRows(withIndexesChanged: changed)
            } else { table.reloadData() }
        }
        show(row: after)
        // 펼치기 전부터 고른 줄이었으면 스스로 굴리지 않는다.
        if let after { table.scrollRowToVisible(after) }
        superview.map { FocusOrder.link($0) }
        if hadFocus, !FocusOrder.holds(self, in: window) { window?.makeFirstResponder(table) }
    }

    override var count: Int { spots.isEmpty ? 0 : spots.count + 1 }
    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool { spot(row) != nil }

    override func rowHeight(_ index: Int) -> CGFloat {
        laidOut = width
        guard let spot = spot(index) else { return measure(index) }
        // 수백 줄의 높이를 한꺼번에 묻는다. 접힌 줄은 만들어 보지 않고 센다.
        guard spot.id == opened else { return 31 + CGFloat(DiffLine.of(spot, isOpen: false).count) * DiffLines.height }
        let width = width
        if let measured, measured.width == width { return measured.height }
        let height = measure(index)
        measured = (width, height)
        return height
    }

    private func measure(_ index: Int) -> CGFloat {
        let view = cell(index)
        view.widthAnchor.constraint(equalToConstant: width).isActive = true
        // 여러 줄로 접히는 글은 폭이 정해진 뒤에야 높이를 안다.
        view.layoutSubtreeIfNeeded()
        return view.fittingSize.height.rounded(.up)
    }

    private var width: CGFloat { max(120, table.enclosingScrollView?.contentSize.width ?? SidebarView.width) }

    override func cell(_ index: Int) -> NSView {
        guard let spot = spot(index) else { return leadRow() }
        let isOpen = spot.id == opened
        let left = spot.changeCount - 1
        let lines = DiffLines(DiffLine.of(spot, isOpen: isOpen, isFile: isFile), isCompact: !isOpen, more: !isOpen && left > 0 ? "외 \(left.formatted())" : nil, ground: isOpen ? Palette.chrome : nil)
        var parts: [NSView] = [ChangeHead(spot.number, ReviewWords.place(spot), isOpen: isOpen), lines]
        if isOpen, !isFile { parts.append(revert(spot)) }
        let (view, body) = (NSView(), column(parts, spacing: 2))
        if parts.count > 2 { body.setCustomSpacing(Space.small, after: lines) }
        body.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(body)
        for own in parts.prefix(2) { own.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true }
        let bottom = body.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: isOpen ? -Space.small : -7)
        bottom.priority = .defaultHigh
        NSLayoutConstraint.activate([body.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: Self.side), body.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -Self.side), body.topAnchor.constraint(equalTo: view.topAnchor, constant: 4), bottom])
        let canRevert = spot.canRevert && !isFile
        view.toolTip = isOpen ? nil : DiffLine.of(spot, isOpen: false, isFile: isFile).map(\.text).joined(separator: "\n")
        view.setAccessibilityElement(true)
        view.setAccessibilityRole(.staticText)
        view.setAccessibilityLabel(ReviewWords.spoken(spot, isOpen: isOpen, isFile: isFile, acts: canRevert ? "되돌리기 있음" : nil))
        if canRevert { view.setAccessibilityCustomActions([NSAccessibilityCustomAction(name: Self.title) { [weak self] in self?.onRevert(spot); return true }]) }
        return view
    }

    /// `− 회신.hwpx  + 지금 문서`
    private func leadRow() -> NSView {
        let words = ChangeWords(page: nil, nil, was: subject?.name ?? "", now: "지금 문서", isQuiet: false)
        var lines: [NSView] = [words]
        if let note = subject?.note, !note.isEmpty {
            let text = Label(note, Typeface.label, Palette.secondaryText, wraps: true)
            text.preferredMaxLayoutWidth = width - Space.large * 2
            lines.append(text)
        }
        let line = column(lines, spacing: Space.tiny)
        line.edgeInsets = NSEdgeInsets(top: 4, left: Space.large, bottom: Space.small, right: Space.large)
        for own in lines { own.widthAnchor.constraint(equalTo: line.widthAnchor, constant: -Space.large * 2).isActive = true }
        line.toolTip = words.text
        line.setAccessibilityElement(true)
        line.setAccessibilityRole(.staticText)
        line.setAccessibilityLabel([words.spoken, subject?.note ?? ""].filter { !$0.isEmpty }.joined(separator: ", "))
        return line
    }

    static let title = "이 변경만 되돌리기"
    static let refusal = "다른 변경과 이어져 있어 따로 되돌릴 수 없습니다. 비교를 끝내고 작업 기록에서 이전 시점으로 갈 수 있습니다"

    private func revert(_ spot: ReviewSpot) -> NSView {
        let own = PillButton(Self.title, height: 26) { [weak self] in self?.onRevert(spot) }
        own.isEnabled = spot.canRevert
        own.toolTip = spot.canRevert ? "이전 내용으로 되돌립니다. ⌘Z로 취소할 수 있습니다" : Self.refusal
        return own
    }

    /// 누르면 펼치기만 한다. 초점은 목록에 남아 화살표로 이어 다닌다.
    override func pick(_ index: Int) { spot(index).map(onOpen) }
    override func follow(_ index: Int) { spot(index).map(onOpen) }
    /// Return은 본문의 그곳으로 간다.
    override func enter(_ index: Int) {
        spot(index).map(onOpen)
        onReturn()
    }
}

/// 펼친 줄의 단추에도 Tab으로 닿는 표
@MainActor
private final class HoldingTable: NSTableView, HoldsStops {}
