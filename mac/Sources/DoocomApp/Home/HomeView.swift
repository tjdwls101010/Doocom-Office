import AppKit
import DesignSystem
import DoocomKit

/// 홈. 문서를 찾고 새로 시작하는 곳이라 문서의 목록이 주인공이다.
@MainActor
final class HomeView: Surface, OpeningScreen {
    private let recents: () -> [URL]
    private let side: HomeSidebar
    private let content = Surface(Palette.panel)
    private let tiles = NewTiles()
    private let table = DocumentTable("최근 문서")
    private let (new, known) = (Label("새 문서", Typeface.title), Label("최근 문서", Typeface.title))
    private let empty = Label("최근 문서 없음", Typeface.body, Palette.secondaryText)
    /// 목록의 머리에 있는 것과, 목록이 비었을 때 그 자리에 있는 것
    private lazy var open = PushButton("문서 열기…") { [weak self] in self?.onOpen() }
    private lazy var openFirst = PushButton("문서 열기…", isPrimary: true) { [weak self] in self?.onOpen() }
    /// 맨 위의 안내 하나. 처음 켠 사람이 모습을 고르는 카드이거나, 한글 문서를 두컴으로 열자는 한 줄이다.
    private let notice: NSView?
    private var gallery: TemplateGallery?
    private let line = Hairline(vertical: true)
    private(set) var place = HomePlace.recents

    var onNew: (NewPaper) -> Void { get { tiles.onNew } set { tiles.onNew = newValue } }
    var onTemplate: (Template) -> Void = { _ in }
    var onOpen: () -> Void = {}
    var onFiles: ([URL]) -> Void { get { table.onOpen } set { table.onOpen = newValue } }
    var onRemove: ([URL]) -> Void = { _ in }
    var onUpdate: () -> Void { get { side.onUpdate } set { side.onUpdate = newValue } }

    /// `looks`는 모습을 고른 적이 없는 사람에게만 보일 카드, `offer`는 한글 문서를 두컴으로 열자는 한 줄이다. 둘 다 있으면 카드가 먼저다.
    init(recents: @escaping () -> [URL], looks: LookCards? = nil, offer: OpenerOffer? = nil, onSettings: @escaping () -> Void = {}) {
        self.recents = recents
        side = HomeSidebar(onSettings: onSettings)
        notice = looks ?? offer
        super.init(Palette.sheet)
        registerForDraggedTypes([.fileURL])
        setFrameSize(NSSize(width: 1100, height: 760))
        Backdrop(solid: Palette.panel).lay(under: self)
        for view in [side, line, content] { addSubview(view) }
        for view in [notice, new, tiles, known, open, table, empty, openFirst].compactMap({ $0 }) { content.addSubview(view) }
        offer?.next = { [weak self] in self?.start }
        offer?.onGone = { [weak self] in self?.needsLayout = true }
        tiles.onTemplate = { [weak self] in self?.onTemplate($0) }
        table.onRemove = { [weak self] in
            self?.onRemove($0)
            self?.reload()
        }
        side.onShow = { [weak self] in self?.look(at: $0) }
        side.onEnter = { [weak self] in self?.focusStart() }
        side.select(.recents)
        // 날이 바뀌면 '오늘'이 어제가 된다.
        for name in [Recents.changed, .NSCalendarDayChanged] { NotificationCenter.default.addObserver(self, selector: #selector(reload), name: name, object: nil) }
        reload()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 글쇠를 받을 곳. 최근 문서가 있으면 그 목록이라 Return으로 바로 연다.
    var start: NSView? { gallery?.start ?? (table.shown.isEmpty ? tiles.first : table.list) }

    func focusStart() { start.map { _ = window?.makeFirstResponder($0) } }

    /// 최근 문서를 다시 읽는다.
    @objc func reload() {
        table.show(recents().map(DocumentEntry.init(reading:)))
        let isEmpty = table.shown.isEmpty
        (open.isHidden, table.isHidden, empty.isHidden, openFirst.isHidden) = (isEmpty, isEmpty, !isEmpty, !isEmpty)
        needsLayout = true
    }

    func show(_ place: HomePlace) { side.select(place) }

    private func look(at place: HomePlace) {
        guard self.place != place else { return }
        self.place = place
        gallery?.removeFromSuperview()
        gallery = nil
        if place == .templates {
            let own = TemplateGallery(onStart: { [weak self] in self?.onTemplate($0) }, onLeave: { [weak self] in
                self?.show(.recents)
                self?.focusStart()
            })
            addSubview(own)
            gallery = own
        }
        content.isHidden = place != .recents
        needsLayout = true
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self, name: NSWindow.didBecomeKeyNotification, object: nil)
        // 다른 곳에서 문서를 고치거나 지우고 돌아왔을 수 있다.
        if let window { NotificationCenter.default.addObserver(self, selector: #selector(reload), name: NSWindow.didBecomeKeyNotification, object: window) }
    }

    // MARK: 놓기

    /// 목록이 이보다 낮아지면 위의 것을 거둔다.
    private static let leastList: CGFloat = 180
    /// 글은 제 틀의 왼쪽에서 이만큼 들어가 그려진다. 카드와 목록의 왼쪽에 맞춘다.
    private static let inset: CGFloat = 2

    override func layout() {
        super.layout()
        let (edge, top) = (HomeSidebar.width, safeAreaInsets.top)
        side.frame = CGRect(x: 0, y: 0, width: edge, height: bounds.height)
        line.frame = CGRect(x: edge, y: 0, width: 1, height: bounds.height)
        let right = CGRect(x: edge + 1, y: 0, width: max(0, bounds.width - edge - 1), height: bounds.height)
        content.frame = right
        gallery?.frame = right
        let (margin, width) = (Space.huge + Space.tiny, max(0, right.width - 2 * (Space.huge + Space.tiny)))
        var y = top + Space.large
        func put(_ view: NSView, _ height: CGFloat, after gap: CGFloat) {
            view.frame = CGRect(x: margin, y: y, width: width, height: height)
            y += height + gap
        }
        if let notice, !notice.isHidden {
            notice.frame.size.width = width
            put(notice, notice.fittingSize.height, after: Space.huge + Space.tiny)
        }
        let title = new.intrinsicContentSize.height
        // 낮은 윈도우에서는 목록이 먼저다. 새 문서는 탭 줄과 메뉴에도 있다.
        let needed = title + Space.medium + NewTiles.height + Space.huge + Space.tiny + Height.control + Space.small + Self.leastList
        let hasTiles = table.isHidden || y + needed <= bounds.height
        (new.isHidden, tiles.isHidden) = (!hasTiles, !hasTiles)
        if hasTiles {
            put(new, title, after: Space.medium)
            new.frame.origin.x -= Self.inset
            put(tiles, NewTiles.height, after: Space.huge + Space.tiny)
        }
        let size = open.intrinsicContentSize
        known.frame = CGRect(x: margin - Self.inset, y: y + (Height.control - title) / 2, width: width - size.width - Space.small, height: title)
        open.frame = CGRect(x: margin + width - size.width, y: y, width: size.width, height: size.height)
        y += Height.control + Space.small
        table.frame = CGRect(x: margin, y: y, width: width, height: max(0, bounds.height - y))
        empty.frame = CGRect(x: margin - Self.inset, y: y, width: width, height: empty.intrinsicContentSize.height)
        openFirst.frame = CGRect(origin: CGPoint(x: margin, y: empty.frame.maxY + Space.medium), size: openFirst.intrinsicContentSize)
    }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { DocumentDrop.files(sender.draggingPasteboard).isEmpty ? [] : .copy }
    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool { DocumentDrop.take(DocumentDrop.files(sender.draggingPasteboard)) }
}
