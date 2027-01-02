import AppKit
import DesignSystem
import DoocomKit

/// 홈에서 볼 수 있는 곳
enum HomePlace: CaseIterable {
    case recents, templates
    var name: String { self == .recents ? "최근 문서" : "템플릿" }
    fileprivate var icon: Icon { .symbol(self == .recents ? "clock" : "doc.on.doc") }
}

/// 홈의 왼쪽. 어디를 볼지 고르고, 맨 아래에 새 버전과 설정이 있다.
@MainActor
final class HomeSidebar: Surface {
    static let width = SidebarView.width
    let list = NamedList()
    var onShow: (HomePlace) -> Void = { _ in }
    /// 고른 곳으로 들어간다.
    var onEnter: () -> Void = {}
    var onUpdate: () -> Void = {}
    /// 새 버전이 있을 때만 있는 단추의 자리
    private let update = NSView()

    init(onSettings: @escaping () -> Void) {
        super.init(Palette.frame)
        list.names = HomePlace.allCases.map(\.name)
        (list.rowHeight, list.dataSource, list.delegate) = (28, self, self)
        list.onPick = { [weak self] _ in self?.onEnter() }
        list.setAccessibilityLabel("홈")
        let brand = row([LogoView(.leaf, size: 24), Label(Brand.current.name, Typeface.heading)], spacing: Space.small)
        let settings = ToolButton("설정", icon: .symbol("gearshape"), look: .named) { _ in onSettings() }
        settings.takesFocus = true
        let foot = column([update, settings], spacing: Space.small)
        let scroll = list.inScroll()
        for view in [brand, scroll, foot] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            brand.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: Space.large), brand.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.huge), brand.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -Space.small),
            scroll.topAnchor.constraint(equalTo: brand.bottomAnchor, constant: Space.large), scroll.leadingAnchor.constraint(equalTo: leadingAnchor), scroll.trailingAnchor.constraint(equalTo: trailingAnchor), scroll.bottomAnchor.constraint(equalTo: foot.topAnchor, constant: -Space.small),
            foot.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.small + Space.tiny), foot.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Space.medium),
        ])
        NotificationCenter.default.addObserver(self, selector: #selector(showUpdate), name: Updates.changed, object: nil)
        showUpdate()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func select(_ place: HomePlace) { HomePlace.allCases.firstIndex(of: place).map { list.selectRowIndexes([$0], byExtendingSelection: false) } }

    @objc private func showUpdate() {
        let title = Updates.shared.badge
        update.isHidden = title == nil
        guard title != (update.subviews.first as? ToolButton)?.title else { return }
        update.subviews.forEach { $0.removeFromSuperview() }
        guard let title else { return }
        let own = ToolButton(title, icon: .symbol("arrow.down.circle"), look: .named) { [weak self] _ in self?.onUpdate() }
        own.takesFocus = true
        own.pin(to: update)
    }
}

extension HomeSidebar: NSTableViewDataSource, NSTableViewDelegate {
    func numberOfRows(in tableView: NSTableView) -> Int { HomePlace.allCases.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow() }
    func tableViewSelectionDidChange(_ notification: Notification) { if HomePlace.allCases.indices.contains(list.selectedRow) { onShow(HomePlace.allCases[list.selectedRow]) } }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        let own = HomePlace.allCases[index]
        let icon = NSImageView(image: own.icon.image(points: 13.5))
        icon.contentTintColor = Palette.text
        icon.setAccessibilityElement(false)
        icon.fixed(width: 18)
        let line = row([icon, Label(own.name)], spacing: Space.small)
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.large)
        return line
    }
}
