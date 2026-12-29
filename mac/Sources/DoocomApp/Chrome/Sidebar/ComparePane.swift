import AppKit
import DesignSystem
import DoocomKit

/// 비교하는 동안 기록의 자리에 있는, 바뀐 곳의 목록. 줄을 고르면 본문이 그리로 가고 앞의 글과 '이곳만 되돌리기'가 펼쳐진다.
@MainActor
final class ComparePane: SidebarList {
    private(set) var spots: [ReviewSpot] = []
    private(set) var opened: UInt64?
    var onOpen: (ReviewSpot) -> Void = { _ in }
    var onRevert: (ReviewSpot) -> Void = { _ in }
    var onReturn: () -> Void = {}
    /// 폭이 바뀌면 다시 재는, 펼친 줄의 높이
    private var measured: (width: CGFloat, height: CGFloat)?
    private static let left: CGFloat = 38
    private static let most = 12

    init() { super.init("바뀐 곳", table: HoldingTable()) }

    /// `report`가 없으면 아직 세지 못했거나 비교를 끝냈다.
    func show(_ report: ReviewReport?, opened: UInt64?) {
        let now = report?.spots ?? []
        explain(report != nil && now.isEmpty ? "바뀐 곳이 없습니다." : nil)
        guard now != spots || opened != self.opened else { return }
        let before = self.opened.flatMap { id in spots.firstIndex { $0.id == id } }
        let isSameList = now == spots
        (spots, self.opened, measured) = (now, opened, nil)
        let after = opened.flatMap { id in spots.firstIndex { $0.id == id } }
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

    override var count: Int { spots.count }

    override func rowHeight(_ index: Int) -> CGFloat {
        guard spots[index].id == opened else { return 40 }
        let width = width
        if let measured, measured.width == width { return measured.height }
        let view = cell(index)
        view.widthAnchor.constraint(equalToConstant: width).isActive = true
        let height = view.fittingSize.height.rounded(.up)
        measured = (width, height)
        return height
    }

    /// 줄의 폭. 여러 줄로 접히는 글은 폭을 알려 주어야 높이를 바로 잰다.
    private var width: CGFloat { max(120, table.enclosingScrollView?.contentSize.width ?? SidebarView.width) }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        // 막대를 늘 보이게 바꾸면 목록의 폭이 달라진다.
        if let measured, measured.width != table.enclosingScrollView?.contentSize.width, let at = spots.firstIndex(where: { $0.id == opened }) { table.noteHeightOfRows(withIndexesChanged: [at]) }
    }

    override func cell(_ index: Int) -> NSView {
        let (spot, isOpen) = (spots[index], spots[index].id == opened)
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
                let old = Label("그때: \(before)", Typeface.body, Palette.secondaryText, wraps: true)
                if let changed {
                    let own = NSMutableAttributedString(string: "그때: ", attributes: [.font: Typeface.body, .foregroundColor: Palette.secondaryText])
                    own.append(ChangeRow.told(changed.old, Palette.secondaryText))
                    old.attributedStringValue = own
                }
                (old.maximumNumberOfLines, old.toolTip) = (Self.most, before)
                old.cell?.truncatesLastVisibleLine = true
                lines.append(old)
            }
            lines.append(revert(spot))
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
        view.setAccessibilityLabel(Self.spoken(spot, place, words.value, isOpen: isOpen))
        if spot.canRevert { view.setAccessibilityCustomActions([NSAccessibilityCustomAction(name: Self.title) { [weak self] in self?.onRevert(spot); return true }]) }
        return view
    }

    private static let title = "이곳만 되돌리기"

    private func revert(_ spot: ReviewSpot) -> NSView {
        let own = PillButton(Self.title, height: 26) { [weak self] in self?.onRevert(spot) }
        own.isEnabled = spot.canRevert
        own.toolTip = spot.canRevert ? "그때의 것으로 되돌립니다. ⌘Z로 다시 살릴 수 있습니다" : "다른 곳과 이어져 있어 따로 되돌릴 수 없습니다. 비교를 끝내고 작업 기록에서 그때로 갈 수 있습니다"
        return own
    }

    private static func spoken(_ spot: ReviewSpot, _ place: String, _ value: String, isOpen: Bool) -> String {
        let before = isOpen && spot.kind != .removed ? spot.before.map { "그때의 글: \($0)" } : nil
        return ["\(spot.number)번", place, value, before ?? "", spot.canRevert ? "되돌리기 있음" : ""].filter { !$0.isEmpty }.joined(separator: ", ")
    }

    /// 누르면 펼치기만 한다. 초점은 목록에 남아 화살표로 이어 다닌다.
    override func pick(_ index: Int) { onOpen(spots[index]) }
    override func follow(_ index: Int) { onOpen(spots[index]) }
    /// Return은 본문의 그곳으로 간다.
    override func enter(_ index: Int) {
        onOpen(spots[index])
        onReturn()
    }
}

/// 펼친 줄의 단추에도 Tab으로 닿는 표
@MainActor
private final class HoldingTable: NSTableView, HoldsStops {}
