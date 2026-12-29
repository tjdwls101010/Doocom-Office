import AppKit
import DesignSystem
import DoocomKit

/// 비교하는 동안 기록의 자리에 있는, 바뀐 곳의 목록. 줄을 고르면 본문이 그리로 가고 앞의 글과 '이 변경만 되돌리기'가 펼쳐진다.
@MainActor
final class ComparePane: SidebarList {
    private(set) var spots: [ReviewSpot] = []
    private(set) var opened: UInt64?
    /// 파일과 견줄 때 목록의 첫 줄에 하는 말. 번호와 쐐기가 무엇인지가 지난 때와 견줄 때와 다르게 읽힐 수 있다.
    private(set) var lead: String?
    private var first: Int { lead == nil ? 0 : 1 }
    private func spot(_ row: Int) -> ReviewSpot? { spots.indices.contains(row - first) ? spots[row - first] : nil }
    var onOpen: (ReviewSpot) -> Void = { _ in }
    var onRevert: (ReviewSpot) -> Void = { _ in }
    var onReturn: () -> Void = {}
    /// 폭이 바뀌면 다시 재는, 펼친 줄의 높이
    private var measured: (width: CGFloat, height: CGFloat)?
    private static let left: CGFloat = 38
    private static let most = 12

    init() { super.init("바뀐 곳", table: HoldingTable()) }

    /// `report`가 없으면 아직 세지 못했거나 비교를 끝냈다. `file`은 견주는 것이 파일일 때 그 이름이다.
    func show(_ report: Comparison?, opened: UInt64?, file: String?) {
        let now = report?.spots ?? []
        let lead = file.flatMap { name in report.map { Self.lead(name, $0) } }
        explain(report != nil && now.isEmpty ? ["바뀐 곳이 없습니다.", Self.skipped(report?.skipped ?? 0)].compactMap { $0 }.joined(separator: "\n\n") : nil)
        guard now != spots || opened != self.opened || lead != self.lead else { return }
        let before = self.opened.flatMap { id in spots.firstIndex { $0.id == id } }.map { $0 + first }
        let isSameList = now == spots && lead == self.lead
        (spots, self.opened, measured, self.lead) = (now, opened, nil, lead)
        let after = opened.flatMap { id in spots.firstIndex { $0.id == id } }.map { $0 + first }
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

    private static func skipped(_ count: Int) -> String? { count == 0 ? nil : "눈에 보이지 않는 차이 \(count.formatted())개는 제외했습니다." }

    private static func lead(_ file: String, _ own: Comparison) -> String {
        [own.isUnrelated ? "같은 글이 거의 없는 서로 다른 문서입니다." : nil, "번호와 함께 칠한 글은 지금 문서에만 있고, ▲ 자리에는 \(file)에만 있는 글이 있습니다.", skipped(own.skipped)].compactMap { $0 }.joined(separator: " ")
    }

    override var count: Int { spots.count + first }
    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool { spot(row) != nil }

    override func rowHeight(_ index: Int) -> CGFloat {
        let isLead = spot(index) == nil
        guard isLead || spot(index)?.id == opened else { return 40 }
        let width = width
        if !isLead, let measured, measured.width == width { return measured.height }
        let view = cell(index)
        view.widthAnchor.constraint(equalToConstant: width).isActive = true
        let height = view.fittingSize.height.rounded(.up)
        if !isLead { measured = (width, height) }
        return height
    }

    /// 줄의 폭. 여러 줄로 접히는 글은 폭을 알려 주어야 높이를 바로 잰다.
    private var width: CGFloat { max(120, table.enclosingScrollView?.contentSize.width ?? SidebarView.width) }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        // 막대를 늘 보이게 바꾸면 목록의 폭이 달라진다.
        if let measured, measured.width != table.enclosingScrollView?.contentSize.width, let at = spots.firstIndex(where: { $0.id == opened }) { table.noteHeightOfRows(withIndexesChanged: IndexSet([at + first] + (lead == nil ? [] : [0]))) }
    }

    override func cell(_ index: Int) -> NSView {
        guard let spot = spot(index) else { return leadRow() }
        let isOpen = spot.id == opened
        let words = ReviewWords.line(spot)
        let place = [spot.page.map { "\($0)쪽" }, spot.kind == .setting ? nil : spot.label?.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces)].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
        let value = Label(words.value, isOpen ? Typeface.strong : Typeface.body, Palette.text, wraps: isOpen)
        value.toolTip = isOpen ? nil : words.value
        var lines: [NSView] = [value, Label(place, Typeface.label, Palette.secondaryText)]
        if isOpen {
            let changed = ReviewWords.changed(spot)
            if let changed { value.attributedStringValue = ChangeRow.told(changed.new, Palette.text) }
            value.maximumNumberOfLines = Self.most
            value.cell?.truncatesLastVisibleLine = true
            if let before = spot.before?.trimmingCharacters(in: .whitespacesAndNewlines), !before.isEmpty, spot.kind != .removed {
                let old = Label("\(then): \(before)", Typeface.body, Palette.secondaryText, wraps: true)
                if let changed {
                    let own = NSMutableAttributedString(string: "\(then): ", attributes: [.font: Typeface.body, .foregroundColor: Palette.secondaryText])
                    own.append(ChangeRow.told(changed.old, Palette.secondaryText))
                    old.attributedStringValue = own
                }
                (old.maximumNumberOfLines, old.toolTip) = (Self.most, before)
                old.cell?.truncatesLastVisibleLine = true
                lines.append(old)
            }
            // 다른 파일의 글을 이 문서로 가져오지는 않는다.
            if lead == nil { lines.append(revert(spot)) }
        }
        for case let own as Label in lines {
            own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            if isOpen { own.preferredMaxLayoutWidth = width - Self.left - Space.large }
        }
        let body = column(lines, spacing: isOpen ? 6 : 1)
        body.setCustomSpacing(1, after: value)
        if isOpen, lines.count > 2 { body.setCustomSpacing(8, after: lines[lines.count - 2]) }
        let (view, badge) = (NSView(), Badge(spot.number))
        for own in [badge, body] as [NSView] {
            own.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(own)
        }
        for own in lines where own is Label { own.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true }
        let bottom = body.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -8)
        bottom.priority = .defaultHigh
        NSLayoutConstraint.activate([
            badge.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: Space.large - 4), badge.topAnchor.constraint(equalTo: view.topAnchor, constant: 5),
            body.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: Self.left), body.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -Space.large), body.topAnchor.constraint(equalTo: view.topAnchor, constant: 5), bottom,
        ])
        view.setAccessibilityElement(true)
        view.setAccessibilityRole(.staticText)
        view.setAccessibilityLabel(spoken(spot, place, words.value, isOpen: isOpen))
        if spot.canRevert { view.setAccessibilityCustomActions([NSAccessibilityCustomAction(name: Self.title) { [weak self] in self?.onRevert(spot); return true }]) }
        return view
    }

    /// 앞의 글을 부르는 말
    private var then: String { lead == nil ? "이전" : "비교한 파일" }

    private func leadRow() -> NSView {
        let text = Label(lead ?? "", Typeface.label, Palette.secondaryText, wraps: true)
        text.preferredMaxLayoutWidth = width - Space.large * 2
        let line = column([text])
        line.edgeInsets = NSEdgeInsets(top: 2, left: Space.large, bottom: Space.medium, right: Space.large)
        text.widthAnchor.constraint(equalTo: line.widthAnchor, constant: -Space.large * 2).isActive = true
        return line
    }

    private static let title = "이 변경만 되돌리기"

    private func revert(_ spot: ReviewSpot) -> NSView {
        let own = PillButton(Self.title, height: 26) { [weak self] in self?.onRevert(spot) }
        own.isEnabled = spot.canRevert
        own.toolTip = spot.canRevert ? "이전 내용으로 되돌립니다. ⌘Z로 취소할 수 있습니다" : "다른 변경과 이어져 있어 따로 되돌릴 수 없습니다. 비교를 끝내고 작업 기록에서 이전 시점으로 갈 수 있습니다"
        return own
    }

    private func spoken(_ spot: ReviewSpot, _ place: String, _ value: String, isOpen: Bool) -> String {
        let before = isOpen && spot.kind != .removed ? spot.before.map { "\(then) 내용: \($0)" } : nil
        return ["\(spot.number)번", place, value, before ?? "", spot.canRevert ? "되돌리기 있음" : ""].filter { !$0.isEmpty }.joined(separator: ", ")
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
