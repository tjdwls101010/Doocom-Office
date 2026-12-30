import AppKit
import DesignSystem
import DoocomKit

@MainActor
protocol PageViewDelegate: AnyObject {
    /// 커서나 선택이 바뀌었다. `contentChanged`면 문서의 내용도 바뀌었을 수 있다.
    func pageViewDidChange(contentChanged: Bool)
    /// 엔진이 입력을 받지 않았다. `reason`은 사용자에게 보여 줄 문장이다.
    func pageView(_ view: PageView, refused reason: String)
    /// 단축키면 처리하고 참을 준다. 거짓이면 입력기에 넘긴다.
    func pageView(_ view: PageView, handles event: NSEvent) -> Bool
    func pageView(_ view: PageView, run call: EngineCall)
    func pageView(_ view: PageView, menuFor event: NSEvent) -> NSMenu?
    func pageViewDidScrollOrZoom()
    /// ⌘을 누른 채 누른 곳에 링크가 있으면 열고 참을 준다.
    func pageView(_ view: PageView, opensLinkOnPage page: Int, at point: CGPoint) -> Bool
    /// 지금 쓸 수 있는 명령인가
    func pageView(_ view: PageView, allows command: CommandID) -> Bool
    /// 마우스로 다른 일을 하거나 초점을 잃었다. 기다리던 둘째 키는 오지 않는다.
    func pageViewStopsKeys(_ view: PageView)
    /// 고치고 있는 머리말이 어느 쪽에도 보이지 않게 되었거나, 다시 보이거나 거기서 나왔다.
    func pageView(_ view: PageView, isOutOfSight: Bool)
    /// 지금은 본문을 누르거나 칠 수 없으면, 무엇이 먼저인지 보이고 참을 준다.
    func pageViewHolds(_ view: PageView) -> Bool
    /// 입혀 보던 것이 있으면 그만두고 참을 준다.
    func pageViewCancelsTrial(_ view: PageView) -> Bool
    /// ⎋를 눌렀다. 본문 위에 떠 있는 작은 단추가 있으면 거두고 참을 준다.
    func pageViewDismisses(_ view: PageView) -> Bool
    /// ⎋를 눌렀는데 놓을 것(고른 칸과 개체, 고치던 머리말)이 없다.
    func pageViewHasNothingToLeave(_ view: PageView)
    /// 두컴 AI가 고친 곳의 번호를 눌렀다.
    func pageView(_ view: PageView, opensMark id: UInt64)
    /// 마우스가 바뀐 곳에 있다. 떠났으면 `nil`이다.
    func pageView(_ view: PageView, hovers place: ReviewMarks.Place?)
    /// 본문 위에 뜬 판이 마우스를 가리고 있는가
    func pageViewIsCovered(_ view: PageView) -> Bool
    /// 본문에서 두 번 눌러 부른 명령
    func pageView(_ view: PageView, performs command: CommandID)
    /// 되돌리거나 다시 실행하거나 작업 기록을 따라 옮겨 갔다.
    func pageViewDidTravel(_ view: PageView)
    /// 문서에 남지 않은, 입혀 보는 모습이 바뀌었다.
    func pageViewDidTry(_ view: PageView)
    /// 창 밖으로 끌고 나간 개체에 든 그림들. 없으면 개체를 옮기는 끌기 그대로다.
    func pageView(_ view: PageView, picturesIn object: String) -> PictureAlbum?
}

extension PageViewDelegate {
    func pageViewStopsKeys(_ view: PageView) {}
    func pageView(_ view: PageView, isOutOfSight: Bool) {}
    func pageViewHolds(_ view: PageView) -> Bool { false }
    func pageViewCancelsTrial(_ view: PageView) -> Bool { false }
    func pageViewDidTry(_ view: PageView) {}
    func pageViewDidTravel(_ view: PageView) {}
    func pageView(_ view: PageView, picturesIn object: String) -> PictureAlbum? { nil }
    func pageView(_ view: PageView, opensMark id: UInt64) {}
    func pageView(_ view: PageView, hovers place: ReviewMarks.Place?) {}
    func pageViewIsCovered(_ view: PageView) -> Bool { false }
    func pageView(_ view: PageView, performs command: CommandID) {}
    func pageViewDismisses(_ view: PageView) -> Bool { false }
    func pageViewHasNothingToLeave(_ view: PageView) {}
}

/// 쪽들을 한 쪽이나 두 쪽씩 세로로 늘어놓고 그린다. 글자 입력은 `PageView+Input.swift`, 손잡이는 `PageView+Handles.swift`, 접근성은 `PageView+Accessibility.swift`에 있다.
@MainActor
public final class PageView: NSView, ShowsAccent {
    let session: EngineSession
    weak var delegate: PageViewDelegate?

    /// 쪽 사이와 바깥의 여백(포인트, 확대해도 같다)
    static let gap: CGFloat = 24
    nonisolated static let zoomRange: ClosedRange<CGFloat> = 0.25...5

    private(set) var zoom: CGFloat = 1.25
    /// 쪽마다의 자리. 화면이 바뀔 때마다 다시 만든다.
    private(set) var pageFrames: [CGRect] = []
    /// 나란히 놓인 쪽들. 한 쪽 보기면 쪽마다 한 줄이다.
    private(set) var rows: [Range<Int>] = []
    /// 두 쪽을 1-2, 3-4로 나란히 놓는가
    private(set) var isSpread = false
    /// 한 쪽씩 넘겨 볼 때의 칸들
    var cells = PageCells()
    private let insertionPoint = NSTextInsertionIndicator()
    /// F3 뒤로는 커서를 옮기는 만큼 고른다. Esc나 글자를 치면 끝난다.
    var isExtending = false
    let handles = CanvasHandles()
    /// 끌기 시작한 칸
    private var cellAnchor: (table: String, row: Int, column: Int)?
    /// 끌던 것을 Esc로 버렸다. 놓을 때까지 남은 움직임은 새 끌기가 아니다.
    private var ignoresDrag = false
    /// 두 번이나 세 번 누른 채 끌고 있으면, 누른 횟수와 처음 고른 낱말이나 문단
    private var dragUnit: (clicks: Int, from: String, to: String)?
    let spelling = SpellingMarks()
    let marks = MarksOverlay()
    let lineNumbers = LineNumbers()
    let reviewMarks = ReviewMarks()
    /// 여기서 끌고 있는 글의 두 끝
    var draggedText: (from: String, to: String)?
    /// 고른 글을 누른 채다. 조금 움직이면 끌기 시작한다.
    private var textPress: CGPoint?
    /// 끌어온 것을 놓으면 들어갈 자리
    var dropPlace: TextGap? { didSet { if dropPlace != oldValue { setNeedsDisplay(visibleRect) } } }
    /// 복사하고 붙이는 곳. 시험은 사용자의 클립보드 대신 다른 것을 준다.
    var board: ClipboardBoard = NSPasteboard.general
    /// 마지막에 붙인 것
    var pasted: KeptBoard?
    /// 배포용 문서면 거짓이다. 여는 순간 정해지고 바뀌지 않는다.
    lazy var isEditable = session.state?.editable ?? true
    /// 고치는 중인 머리말·꼬리말·바탕쪽. 본문을 고치는 중이면 `nil`이다.
    private(set) var repeatedKind: RepeatedText.Kind?
    /// 고치는 중인 그 글의 주소
    private(set) var repeatedAt: String?
    private var repeatedPage: Int?
    /// 고치고 있는 머리말이 어느 쪽에도 보이지 않는다.
    private(set) var isOutOfSight = false
    /// 본문이 아닌 것을 고치고 있는가. 그동안 본문은 옅다.
    var isInRepeated: Bool { repeatedKind != nil || isOutOfSight }
    /// 마지막으로 한 번 누르기 전에 고른 것. 두 번 누르기의 첫 누름은 머리말에 들어가려던 것이라, 나올 때 이리로 돌아온다.
    private var beforeClick: Place?
    /// 화면을 읽어 주는 기능이 묻는 동안만 쓰는, 보이는 쪽들의 글
    var spokenText: SpokenText?

    public init(session: EngineSession) {
        self.session = session
        super.init(frame: .zero)
        insertionPoint.color = Palette.accent
        addSubview(insertionPoint)
        autoresizingMask = [.width]
        registerForDraggedTypes(Self.droppable)
        layoutPages()
        updateInsertionPoint()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { true }

    // MARK: 바뀐 것을 화면에

    /// 엔진의 상태가 바뀐 뒤에 부른다.
    func refresh(scrollToCaret: Bool = true, contentChanged: Bool = false) {
        if contentChanged {
            layoutPages()
            handles.forget()
            spelling.forget()
            marks.forget()
            lineNumbers.forget()
            // 긴 문서에서 고친 곳을 다시 세는 데 0.1초쯤 걸린다. 치는 동안에는 앞서 그린 자리를 두고, 손이 쉴 때 창이 다시 물어 온다.
            if session.pageCount < 60 { reviewMarks.forget() }
            spokenText = nil
            hovered = nil
        }
        updateInsertionPoint()
        followRepeated(contentChanged)
        // 보이지 않는 쪽까지 다시 그리게 하면 긴 문서에서 느려진다. 스크롤해 들어올 쪽은 AppKit이 미리 그려 두었을 수 있어 내용이 바뀌면 모두 버린다.
        if contentChanged { needsDisplay = true } else { setNeedsDisplay(visibleRect) }
        inputContext?.invalidateCharacterCoordinates()
        if scrollToCaret { reveal(workingPlace) }
        NSAccessibility.post(element: self, notification: contentChanged ? .valueChanged : .selectedTextChanged)
        delegate?.pageViewDidChange(contentChanged: contentChanged)
    }

    /// 다음 글쇠가 듣는 자리. 개체를 골랐으면 커서는 그것이 달린 문단에 있어 멀 수 있으므로 개체의 네모다.
    private var workingPlace: CGRect {
        let picked = session.context?.isObjectPicked == true ? pickedPlace() : nil
        return viewRect(picked.map { PagePlace(page: $0.page, rect: $0.rect) } ?? session.caret)
    }

    /// 화면보다 큰 것은 조금이라도 보이면 그대로 둔다.
    private func reveal(_ rect: CGRect) {
        // 다른 쪽에 있으면 그 쪽부터 연다.
        if cells.isOn, case let own = cells.index(at: rect.midY), own != cells.now { turn(to: own) }
        let isLarge = rect.width > visibleRect.width || rect.height > visibleRect.height
        if isLarge, visibleRect.intersects(rect) { return }
        scrollToVisible((isLarge ? CGRect(origin: rect.origin, size: CGSize(width: 1, height: 1)) : rect).insetBy(dx: -8, dy: -40))
    }

    /// 입혀 보는 모습이 바뀌었다. 고친 문서가 아니므로 알리지도 저장할 준비도 하지 않고, 보던 곳에 머문다.
    func refreshTrial() {
        layoutPages()
        handles.forget()
        spelling.forget()
        marks.forget()
        lineNumbers.forget()
        reviewMarks.forget()
        spokenText = nil
        updateInsertionPoint()
        needsDisplay = true
        delegate?.pageViewDidTry(self)
    }

    /// 모양을 고르는 동안에는 고른 글을 칠하지 않고 두른다. 칠하면 고르는 글자 색과 음영이 다른 색으로 보인다.
    var outlinesSelection = false { didSet { if outlinesSelection != oldValue { needsDisplay = true } } }

    /// 모양 창이 가리면 안 되는 곳: 고른 글이나 개체, 없으면 커서. 보이는 만큼만이고, 화면의 좌표다.
    var workOnScreen: CGRect {
        let areas = visiblePages.flatMap { session.selectionAreas(on: $0) }.map(viewRect) + [workingPlace]
        let own = areas.reduce(CGRect.null) { $0.union($1.insetBy(dx: -1, dy: 0)) }.intersection(visibleRect)
        guard let window, !own.isNull else { return .null }
        return window.convertToScreen(convert(own, to: nil))
    }

    /// 한 화면을 굴린다. 커서는 두고 보기만 한다.
    func scrollPage(_ way: CGFloat) {
        if cells.isOn { return _ = stepPage(way) }
        let step = max(40, visibleRect.height - 60) * way
        scroll(CGPoint(x: visibleRect.minX, y: min(max(visibleRect.minY + step, 0), max(0, bounds.height - visibleRect.height))))
    }

    /// 이만큼 아래로 굴린다. 끝에서는 멈춘다.
    func scroll(by offset: CGFloat) {
        guard offset != 0 else { return }
        if let range = cells.isOn ? cells.range(height: visibleRect.height) : nil { return scroll(CGPoint(x: visibleRect.minX, y: min(max(visibleRect.minY + offset, range.lowerBound), range.upperBound))) }
        scroll(CGPoint(x: visibleRect.minX, y: min(max(visibleRect.minY + offset, 0), max(0, bounds.height - visibleRect.height))))
    }

    /// 오른쪽에 더 굴릴 수 있는 폭. 두컴 AI가 본문 위에 겹치면 그 아래의 글도 굴려서 볼 수 있어야 한다.
    var spare: CGFloat = 0 {
        didSet {
            guard spare != oldValue else { return }
            layoutPages()
            enclosingScrollView.map { $0.contentView.scroll(to: $0.contentView.constrainBoundsRect($0.contentView.bounds).origin) }
        }
    }

    func layoutPages() {
        let sizes = (0..<session.pageCount).map { session.pageSize($0) }
        rows = stride(from: 0, to: sizes.count, by: isSpread ? 2 : 1).map { $0..<min($0 + (isSpread ? 2 : 1), sizes.count) }
        let visibleWidth = enclosingScrollView?.contentSize.width ?? 0
        let widths = rows.map { room(for: $0.map { sizes[$0] }).width }
        let width = max((widths.max() ?? 0) + Self.gap * 2, visibleWidth)
        // 넘겨 보기면 줄마다 화면만큼의 칸을 주고 그 가운데에 둔다. 칸의 안에서 보던 자리는 높이가 달라져도 지킨다.
        let screen = enclosingScrollView?.contentSize.height ?? 0
        let inner = cells.isOn && cells.all.indices.contains(cells.now) ? visibleRect.minY - cells.all[cells.now].top : 0
        cells.all = []
        var top = Self.gap
        if cells.isOn {
            var edge: CGFloat = 0
            for row in rows {
                let height = max(room(for: row.map { sizes[$0] }).height + Self.gap * 2, screen)
                cells.all.append((edge, height))
                edge += height
            }
            cells.now = min(cells.now, max(0, cells.all.count - 1))
        }
        var line = 0
        pageFrames = zip(rows, widths).flatMap { row, own in
            // 짝이 없는 마지막 쪽은 왼쪽에 혼자 선다. 크기가 다르면 위를 맞춘다.
            var left = ((width - own) / 2).rounded()
            let height = room(for: row.map { sizes[$0] }).height
            if cells.isOn { top = (cells.all[line].top + (cells.all[line].height - height) / 2).rounded() }
            defer { (top, line) = (top + height + Self.gap, line + 1) }
            return row.map { page in
                let scaled = CGSize(width: sizes[page].width * zoom, height: sizes[page].height * zoom)
                defer { left += scaled.width + Self.gap }
                return CGRect(origin: CGPoint(x: left, y: top), size: scaled)
            }
        }
        let size = NSSize(width: width + spare, height: cells.isOn ? cells.all.last.map { $0.top + $0.height } ?? screen : max(top, screen))
        if frame.size != size { super.setFrameSize(size) }
        if cells.isOn, let clip = enclosingScrollView?.contentView, let range = cells.range(height: clip.bounds.height), case let y = min(max(cells.all[cells.now].top + inner, range.lowerBound), range.upperBound), abs(clip.bounds.minY - y) > 0.5 {
            clip.scroll(to: CGPoint(x: clip.bounds.minX, y: y))
            enclosingScrollView?.reflectScrolledClipView(clip)
        }
    }

    /// 나란히 놓인 쪽들이 지금 배율로 차지할 크기. 혼자 남은 쪽도 짝의 자리만큼이다.
    private func room(for sizes: [CGSize]) -> CGSize {
        let alone = isSpread && sizes.count == 1 ? 2 : 1
        let widths = sizes.map(\.width).reduce(0, +) * CGFloat(alone)
        return CGSize(width: widths * zoom + (isSpread ? Self.gap : 0), height: (sizes.map(\.height).max() ?? 0) * zoom)
    }

    /// 이 쪽이 든 줄
    func row(ofPage page: Int) -> Int { isSpread ? page / 2 : page }

    /// 나란히 놓은 쪽들을 모두 덮는 네모
    func rowFrame(ofPage page: Int) -> CGRect? {
        let row = row(ofPage: page)
        guard rows.indices.contains(row) else { return nil }
        return rows[row].map { pageFrames[$0] }.reduce(CGRect.null) { $0.union($1) }
    }

    /// 한 쪽씩이나 두 쪽씩 늘어놓고, 굴려 보거나(`paged`가 거짓) 넘겨 본다. 읽던 글은 제자리에 둔다.
    func arrange(spread: Bool, paged: Bool) {
        guard spread != isSpread || paged != cells.isOn else { return }
        // 두 쪽에서는 화면의 가운데가 두 쪽의 사이다. 배치를 바꾼 뒤로 굴리지 않았으면, 다시 재지 않고 그때 읽던 자리를 잇는다. 다시 재면 한 픽셀 차이로 옆의 쪽이 된다.
        let place = reading.flatMap { $0.seen == visibleRect ? $0.place : nil } ?? pagePoint(readingPoint)
        defer { reading = (visibleRect, place) }
        keep(around: nil, place) { (isSpread, cells.isOn, cells.all) = (spread, paged, []) }
        // 끝에서 튕기면 이웃한 쪽이 비친다.
        enclosingScrollView?.verticalScrollElasticity = paged ? .none : .automatic
        refit()
    }

    /// 배치를 바꿀 때 읽던 자리와, 바꾼 뒤의 화면
    private var reading: (seen: CGRect, place: (page: Int, point: CGPoint))?

    /// 보던 자리로 돌아간다. 넘겨 보기에서 화면의 위끝은 쪽보다 위의 빈 곳일 때가 많아, 여백이 달라지면 앞 칸에 걸린다. 그래서 쪽으로 칸을 정한 뒤 그 안에서 맞춘다.
    func look(at place: (page: Int, point: CGPoint)) {
        let origin = viewRect(PagePlace(page: place.page, rect: CGRect(origin: place.point, size: .zero))).origin
        guard cells.isOn else { return scroll(origin) }
        turn(to: row(ofPage: place.page))
        super.scroll(origin)
    }

    /// 이 자리로 간다. 넘겨 보기면 그 자리의 칸을 먼저 연다.
    public override func scroll(_ point: NSPoint) {
        if cells.isOn { cells.now = cells.index(at: point.y) }
        super.scroll(point)
    }

    /// 스크롤 화면의 너비가 바뀌면 쪽을 다시 가운데에 놓는다.
    public override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutPages()
        updateInsertionPoint()
        delegate?.pageViewDidScrollOrZoom()
    }

    private func updateInsertionPoint() {
        // 머리말로 들어가면 지금 보는 쪽의 것에 커서가 보여야 한다.
        session.look(atPage: pagePoint(CGPoint(x: visibleRect.midX, y: visibleRect.midY)).page)
        let caret = session.caret
        insertionPoint.frame = viewRect(caret).insetBy(dx: -1, dy: 0)
        let focused = window?.firstResponder === self && window?.isKeyWindow == true
        // 감춘 머리말처럼 어느 쪽에도 보이지 않는 글에 있으면 높이가 없다.
        insertionPoint.displayMode = focused && !session.hasSelection && handles.selected == nil && caret.rect.height > 0 ? .automatic : .hidden
    }

    /// 본문과 머리말 사이를 오갔으면, 옅게 한 본문과 잡을 수 있는 것들을 다시 정한다.
    private func followRepeated(_ contentChanged: Bool) {
        let now = session.repeated(onPage: session.caret.page)
        let isHidden = now == nil && session.isRepeatedHidden
        // 보이지 않는 채로 고쳐지면 거듭 알린다.
        if isHidden != isOutOfSight || isHidden && contentChanged { delegate?.pageView(self, isOutOfSight: isHidden) }
        // 머리말의 개체는 고치고 있는 쪽에서만 잡힌다. 같은 머리말이라도 쪽을 옮기면 다시 묻는다.
        let page = now == nil ? nil : session.caret.page
        guard (now?.at, isHidden, page) != (repeatedAt, isOutOfSight, repeatedPage) else { return }
        (repeatedKind, repeatedAt, isOutOfSight, repeatedPage) = (now?.kind, now?.at, isHidden, page)
        handles.forget()
        marks.forget()
        lineNumbers.forget()
        needsDisplay = true
    }

    /// 쪽 위의 네모가 이 화면의 어디인가
    func viewRect(_ place: PagePlace) -> CGRect {
        guard pageFrames.indices.contains(place.page) else { return .zero }
        let page = pageFrames[place.page].origin
        let r = place.rect
        return CGRect(x: page.x + r.minX * zoom, y: page.y + r.minY * zoom, width: r.width * zoom, height: r.height * zoom)
    }

    /// 화면의 점에서 가장 가까운 쪽과 그 쪽 위의 점
    func pagePoint(_ point: CGPoint) -> (page: Int, point: CGPoint) {
        let row = cells.isOn ? rows.indices.contains(cells.index(at: point.y)) ? rows[cells.index(at: point.y)] : 0..<1 : rows.last { pageFrames[$0.lowerBound].minY - Self.gap / 2 <= point.y } ?? rows.first ?? 0..<1
        // 쪽 사이를 누르면 가까운 쪽이다.
        let page = row.dropFirst().last { point.x >= (pageFrames[$0 - 1].maxX + pageFrames[$0].minX) / 2 } ?? row.lowerBound
        let origin = pageFrames.indices.contains(page) ? pageFrames[page].origin : .zero
        return (page, CGPoint(x: (point.x - origin.x) / zoom, y: (point.y - origin.y) / zoom))
    }

    /// 화면에 보이는 쪽들
    var visiblePages: [Int] { pageFrames.indices.filter { pageFrames[$0].intersects(visibleRect) } }

    // MARK: 그리기

    public override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        for (index, frame) in pageFrames.enumerated() where frame.insetBy(dx: -12, dy: -12).intersects(dirtyRect) {
            context.saveGState()
            context.setShadow(offset: CGSize(width: 0, height: -1), blur: 6, color: NSColor.black.withAlphaComponent(0.22).cgColor)
            // 종이는 어두운 화면에서도 희다. 인쇄될 모습이기 때문이다.
            context.setFillColor(.white)
            context.fill(frame)
            context.restoreGState()

            context.saveGState()
            context.clip(to: frame)
            context.saveGState()
            context.translateBy(x: frame.minX, y: frame.minY)
            context.scaleBy(x: zoom, y: zoom)
            session.draw(page: index, in: context)
            if isInRepeated { drawRepeated(on: index, in: context) }
            context.restoreGState()
            let selected = session.selectionAreas(on: index).map(viewRect)
            if outlinesSelection {
                context.addPath(Self.outline(of: selected))
                context.setStrokeColor(Self.outlineColor)
                context.setLineWidth(1.5)
                context.strokePath()
            } else {
                // 바탕색이 있는 칸과 그림에서도 보이게 내용 위에 곱한다. 글자는 검은 채로 남는다. 종이가 늘 희므로 선택 색도 화면의 밝기를 따르지 않는다.
                context.setBlendMode(.multiply)
                Self.selectionColor(isActive: window?.firstResponder === self && Activity.isActive(window)).setFill()
                // 줄과 거기 놓인 글상자처럼 겹치는 네모가 두 번 칠해지지 않게 한 번에 채운다.
                context.addRects(selected)
                context.fillPath()
            }
            context.restoreGState()

            context.setFillColor(NSColor.black.cgColor)
            for area in session.composingAreas(on: index) {
                let r = viewRect(area)
                context.fill(CGRect(x: r.minX, y: r.maxY, width: r.width, height: 1.5))
            }
        }
        reviewMarks.draw(in: self)
        lineNumbers.draw(in: self, dirtyRect)
        marks.draw(in: self, dirtyRect)
        spelling.draw(in: self, dirtyRect)
        handles.draw(in: self)
        drawRuling()
        drawDropPlace()
        if let hint, let hovered { CanvasHandles.drawReading(hint, beside: hovered.at, in: self, isQuiet: true) }
    }

    /// 눈금자에서 끄는 동안의 자리(커서가 있는 쪽의 왼쪽에서 잰 포인트)와 값
    var ruling: (x: CGFloat, reading: String)? { didSet { setNeedsDisplay(visibleRect) } }

    /// 눈금자를 끄는 동안 본문에 세로 안내선을 긋는다. 글의 어디에 맞는지는 눈금자만 보아서는 알 수 없다.
    private func drawRuling() {
        guard let ruling, pageFrames.indices.contains(session.caret.page) else { return }
        let x = pageFrames[session.caret.page].minX + ruling.x * zoom
        let line = NSBezierPath()
        line.move(to: NSPoint(x: x, y: visibleRect.minY))
        line.line(to: NSPoint(x: x, y: visibleRect.maxY))
        line.setLineDash([4, 3], count: 2, phase: 0)
        Palette.accent.setStroke()
        line.stroke()
        CanvasHandles.drawReading(ruling.reading, beside: CGPoint(x: x - 6, y: visibleRect.minY - 8), in: self)
    }

    /// 머리말·꼬리말·바탕쪽을 고치는 동안 나머지를 옅게 하고, 고치는 글과 그 자리의 선을 그 위에 다시 그린다. 같은 글이 있는 쪽마다 그려서 함께 바뀌는 것이 보인다. 그림판의 단위는 쪽의 포인트다.
    private func drawRepeated(on page: Int, in context: CGContext) {
        context.setFillColor(NSColor.white.withAlphaComponent(0.62).cgColor)
        context.fill(CGRect(origin: .zero, size: session.pageSize(page)))
        guard let own = session.repeated(onPage: page) else { return }
        session.drawRepeated(page: page, in: context)
        // 종이는 늘 희므로 밝은 화면의 색을 쓴다.
        NSAppearance(named: .aqua)?.performAsCurrentDrawingAppearance {
            let line = 1 / zoom
            context.setStrokeColor(accents.fill.withAlphaComponent(own.hasCaret ? 0.9 : 0.35).cgColor)
            context.setLineWidth(line)
            context.setLineDash(phase: 0, lengths: [4 * line, 3 * line])
            context.stroke(own.rect.insetBy(dx: -3 * line, dy: -2 * line))
            context.setLineDash(phase: 0, lengths: [])
            guard own.hasCaret else { return }
            let name = switch own.kind { case .header: "머리말"; case .footer: "꼬리말"; case .masterPage: "바탕쪽" }
            let text = NSAttributedString(string: name, attributes: [.font: Typeface.caption.withSize(Typeface.caption.pointSize / zoom), .foregroundColor: accents.on])
            let size = text.size()
            let box = CGRect(x: own.rect.minX - 3 * line, y: own.kind == .footer ? min(own.rect.maxY + 4 * line, session.pageSize(page).height - size.height - 4 * line) : max(own.rect.minY - size.height - 6 * line, 2 * line), width: size.width + 10 * line, height: size.height + 2 * line)
            accents.fill.setFill()
            NSBezierPath(roundedRect: box, xRadius: 3 * line, yRadius: 3 * line).fill()
            text.draw(at: CGPoint(x: box.minX + 5 * line, y: box.minY + line))
        }
    }

    private static let outlineColor = CGColor(srgbRed: 0.23, green: 0.51, blue: 0.96, alpha: 0.75)

    /// 고른 줄들을 한 덩어리로 두르는 선. 줄마다의 네모를 그대로 두르면 줄 사이의 틈마다 선이 두 줄씩 그어진다.
    static func outline(of areas: [CGRect]) -> CGPath {
        let path = CGMutablePath()
        for (index, area) in areas.enumerated() {
            var own = area.insetBy(dx: -2, dy: -1)
            // 바로 아랫줄까지 이어 붙인다. 단이 바뀌거나 표가 끼어 멀면 따로 두른다.
            if index + 1 < areas.count, case let next = areas[index + 1], next.minY >= area.minY + 1, next.minY - area.maxY < area.height * 2, next.minX < area.maxX, next.maxX > area.minX { own.size.height = max(own.height, next.minY - own.minY + 1) }
            path.addRect(own)
        }
        return path.isEmpty ? path : path.normalized()
    }

    private static func selectionColor(isActive: Bool) -> NSColor {
        isActive ? NSColor(srgbRed: 0.70, green: 0.83, blue: 1, alpha: 1) : NSColor(white: 0.86, alpha: 1)
    }

    // MARK: 초점

    public override func becomeFirstResponder() -> Bool {
        // 이 순간에는 창의 firstResponder가 아직 바뀌지 않았다.
        DispatchQueue.main.async { [weak self] in self?.focusChanged() }
        return true
    }

    public override func resignFirstResponder() -> Bool {
        finishComposing()
        stopHolding()
        delegate?.pageViewStopsKeys(self)
        DispatchQueue.main.async { [weak self] in self?.focusChanged() }
        return true
    }

    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        let center = NotificationCenter.default
        center.removeObserver(self)
        guard let window else { return }
        center.addObserver(self, selector: #selector(focusChanged), name: NSWindow.didBecomeKeyNotification, object: window)
        center.addObserver(self, selector: #selector(focusLost), name: NSWindow.didResignKeyNotification, object: window)
        if let clip = enclosingScrollView?.contentView {
            clip.postsBoundsChangedNotifications = true
            center.addObserver(self, selector: #selector(scrolled), name: NSView.boundsDidChangeNotification, object: clip)
        }
    }

    @objc private func focusChanged() {
        updateInsertionPoint()
        setNeedsDisplay(visibleRect)
    }

    @objc private func focusLost() {
        finishComposing()
        delegate?.pageViewStopsKeys(self)
        hovered = nil
        // 놓았다는 사건은 다른 창으로 간다.
        stopHolding()
        focusChanged()
    }

    @objc private func scrolled() {
        forgetSpokenPages()
        hovered = nil
        delegate?.pageViewDidScrollOrZoom()
    }

    // MARK: 마우스

    public override func mouseDown(with event: NSEvent) {
        if delegate?.pageViewHolds(self) == true {
            ignoresDrag = true
            return
        }
        let place = convert(event.locationInWindow, from: nil)
        if case .change(let id) = Press.at(place, extending: event.modifierFlags.contains(.shift), in: self).press {
            ignoresDrag = true
            delegate?.pageView(self, opensMark: id)
            return
        }
        window?.makeFirstResponder(self)
        finishComposing()
        delegate?.pageViewStopsKeys(self)
        (isExtending, ignoresDrag, marginDrag, textPress) = (false, false, nil, nil)
        hovered = nil
        if event.clickCount == 1 { beforeClick = session.place }
        let point = convert(event.locationInWindow, from: nil)
        let target = pagePoint(point)
        if event.modifierFlags.contains(.command), delegate?.pageView(self, opensLinkOnPage: target.page, at: target.point) == true { return }
        // 본문을 고치는 중에 머리말을 두 번 누르면 거기로 들어간다. 이미 들어가 있으면 낱말을 고르는 것이다.
        // 다음 쪽으로 이어진 표의 위 테두리는 머리말에 붙어 있다. 선을 눌렀으면 표다. 머리말 자리에 띄운 로고처럼 첫 누름이 개체를 골랐으면 그 개체다.
        if event.clickCount == 2, repeatedKind == nil, [.content, .margin, .object].contains(Press.at(point, in: self).press), enterRepeated(onPage: target.page, at: target.point) {
            (cellAnchor, dragUnit) = (nil, nil)
            return refresh(scrollToCaret: false)
        }
        let (found, page, rect) = Press.at(point, extending: event.modifierFlags.contains(.shift), in: self)
        let press = event.clickCount > 1 ? found : found.once
        if handles.begin(press, page: page, rect: rect, at: point, in: self) { return }
        if press == .margin { return selectFromMargin(event.clickCount, target) }
        if isOnSelectedText(target, event) {
            textPress = point
            return
        }
        click(event)
        // 고른 채로 바로 끌면 옮긴다.
        guard session.context?.isObjectPicked == true else { return }
        handles.selected = session.context?.object?.object
        let (picked, onPage, area) = Press.at(point, in: self)
        _ = handles.begin(picked, page: onPage, rect: area, at: point, in: self)
    }

    /// 개체를 고르거나 커서를 둔다. ⇧와 함께면 앞의 선택을 늘린다.
    private func click(_ event: NSEvent) {
        let target = pagePoint(convert(event.locationInWindow, from: nil))
        let extending = event.modifierFlags.contains(.shift)
        if !extending, session.selectObject(onPage: target.page, at: target.point) { return refresh(scrollToCaret: false) }
        let start = session.context?.selected.kind == .cells ? cellAnchor.map { "\($0.table)/r\($0.row)c\($0.column)" } : session.place?.from
        session.move(toPage: target.page, point: target.point, extending: extending)
        // 두 번 누르면 낱말을, 세 번 누르면 문단을 고른다.
        cellAnchor = blockAnchor(cell(at: target.page, target.point), from: start)
        selectUnit(event.clickCount, at: target.point)
        dragUnit = event.clickCount < 2 ? nil : session.place.map { (event.clickCount, $0.from, $0.to) }
        refresh(scrollToCaret: false)
    }

    /// 머리말에 들어간다. 나오면 첫 누름이 옮긴 자리가 아니라 누르기 전의 자리다.
    private func enterRepeated(onPage page: Int, at point: CGPoint) -> Bool {
        guard session.enterRepeated(onPage: page, at: point) else { return false }
        guard let beforeClick, session.leaveRepeated() else { return true }
        try? session.select(from: beforeClick.from, to: beforeClick.to)
        return session.enterRepeated(onPage: page, at: point)
    }

    private func selectUnit(_ clicks: Int, at point: CGPoint) { if clicks == 2 { selectWord(at: point) } else if clicks > 2 { selectParagraph() } }

    public override func mouseDragged(with event: NSEvent) {
        if ignoresDrag { return }
        var point = convert(event.locationInWindow, from: nil)
        // 넘겨 보기에서는 화면의 아래끝이 곧 칸의 끝이다. 조금 벗어난 것이 보이지 않는 다음 쪽의 글까지 고르지 않게 한다. 다음 쪽은 끝에 머물러 넘어간 뒤에 고른다.
        if cells.isOn { point.y = min(max(point.y, visibleRect.minY + 1), visibleRect.maxY - 2) }
        if let start = textPress {
            guard hypot(point.x - start.x, point.y - start.y) > 4 else { return }
            textPress = nil
            // 끌기를 시스템이 이어받으면 놓았다는 사건은 오지 않는다.
            ignoresDrag = true
            return dragText(with: event, from: start)
        }
        if handles.isDragging {
            if dragPicture(with: event) { return }
            handles.drag(to: point, isProportional: !event.modifierFlags.contains(.shift), in: self)
            handles.draggingCursor?.set()
            // 보이지 않는 쪽으로도 끌어다 놓게 본문이 따라 굴러간다.
            stopHolding()
            if handles.landing != nil, followsDrag(with: event) { perform(#selector(mouseDragged(with:)), with: event, afterDelay: 0.05, inModes: [.common]) }
            return
        }
        let target = pagePoint(point)
        if let marginDrag {
            selectLines(from: marginDrag, to: target)
            let isScrolling = followsDrag(with: event)
            refresh(scrollToCaret: false)
            stopHolding()
            if isScrolling { perform(#selector(mouseDragged(with:)), with: event, afterDelay: 0.05, inModes: [.common]) }
            return
        }
        if !dragCells(to: target.page, target.point), !dragUnits(to: target.page, target.point) { session.move(toPage: target.page, point: target.point, extending: true) }
        let isScrolling = followsDrag(with: event)
        refresh(scrollToCaret: false)
        // 화면 밖에서 손을 멈추면 사건이 오지 않는다. 놓거나 더 넘길 것이 없을 때까지 스스로 잇는다.
        stopHolding()
        if isScrolling { perform(#selector(mouseDragged(with:)), with: event, afterDelay: 0.05, inModes: [.common]) }
    }

    private func stopHolding() { NSObject.cancelPreviousPerformRequests(withTarget: self) }

    public override func mouseUp(with event: NSEvent) {
        stopHolding()
        leavesEdge()
        (ignoresDrag, marginDrag) = (false, nil)
        // 고른 글을 끌지 않고 놓았다. 거기에 커서를 두려던 것이다.
        if textPress != nil {
            textPress = nil
            return click(event)
        }
        // 잡은 손이나 금지 표시가 남지 않게 지금 자리의 커서로 돌린다.
        let wasDragging = handles.isDragging
        defer { if wasDragging { point(at: convert(event.locationInWindow, from: nil), event.modifierFlags) } }
        // 표의 경계는 커서가 어디 있든 끌 수 있다. 명령이 끝나고 커서를 보이러 가면 끌던 표가 사라진다.
        let shown = visibleRect.origin
        let landing = handles.landing
        do {
            switch try handles.end(in: self) {
            case .dragged(let call?):
                delegate?.pageView(self, run: call)
                scroll(shown)
                // 옮겨 단 개체는 주소가 달라져 고른 것이 풀린다. 이어서 고칠 수 있게 다시 고른다. 글상자는 테두리를 눌러야 골라진다.
                if call.commands == [.objectMove], let landing { pickAgain(landing) }
            case .pressed(let press): release(press, event)
            case .dragged, nil: break
            }
        } catch { delegate?.pageView(self, refused: error.localizedDescription) }
    }

    /// 끌지 않고 놓았다. 두 번 눌렀으면 그것의 속성을 연다. 오른쪽 단추 메뉴의 것과 같은 창이다.
    private func release(_ press: Press, _ event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        let opens = event.clickCount == 2 && event.modifierFlags.isDisjoint(with: [.command, .shift])
        switch press {
        case .move(let object), .anchored(let object):
            // 글상자는 안으로 들어간다. 테두리를 두 번 눌렀으면 들어갈 글이 없다.
            guard !enterTextBox(at: point), opens else { return }
            // 첫 누름에 이미 글상자의 안으로 들어갔으면, 손잡이가 아직 남아 있어도 글을 누른 것이다.
            guard session.context?.isObjectPicked == true else { return click(event) }
            if session.context?.object?.kind == "table" { openTable(object, at: point) } else { delegate?.pageView(self, performs: "object.properties") }
        case .border(let table, _, _), .edge(let table, _):
            // 누른 채 오래 있다 놓으면 `clickCount`가 0이다. 그때도 누른 것이다.
            let isOnLine = event.clickCount > 1 && Press.isOnLine(of: table, point, in: self)
            if opens, isOnLine { openTable(table, at: point) } else if event.clickCount < 3 || !isOnLine { click(event) }
        case .size, .margin, .object, .content, .change: break
        }
    }

    /// 표의 속성은 커서가 있는 표의 것이다. 경계는 표 밖 몇 포인트까지 잡혀, 첫 누름의 커서가 표 밖이나 바깥 표에 있을 수 있다. 그러면 누른 점에 가장 가까운 칸에 커서를 두고 연다.
    private func openTable(_ table: String, at point: CGPoint) {
        let target = pagePoint(point)
        if session.context?.table != table || session.context?.isObjectPicked == true, let rect = handles.geometry(target.page, self).tables.first(where: { $0.table == table })?.rect.insetBy(dx: 3, dy: 3) {
            session.move(toPage: target.page, point: CGPoint(x: min(max(target.point.x, rect.minX), rect.maxX), y: min(max(target.point.y, rect.minY), rect.maxY)), extending: false)
            if session.context?.table != table { try? session.select(from: "\(table)/r1c1/p1@0", to: "\(table)/r1c1/p1@0") }
            refresh(scrollToCaret: false)
        }
        guard session.context?.table == table else { return }
        delegate?.pageView(self, performs: "table.properties")
    }

    private func pickAgain(_ own: (page: Int, rect: CGRect)) {
        let object = handles.geometry(own.page, self).objects.first { abs($0.rect.minX - own.rect.minX) < 2 && abs($0.rect.minY - own.rect.minY) < 2 && abs($0.rect.width - own.rect.width) < 1 }
        guard let object else { return }
        for point in [CGPoint(x: object.rect.midX, y: object.rect.midY), CGPoint(x: object.rect.minX + 1, y: object.rect.midY)] {
            guard session.selectObject(onPage: own.page, at: point) else { continue }
            if session.context?.object?.object == object.object { return refresh(scrollToCaret: false) }
        }
        // 다른 것이 덮고 있으면 고르지 않은 채로 둔다.
        if let place = session.place { try? session.select(from: place.to, to: place.to) }
        refresh(scrollToCaret: false)
    }

    /// 끄는 중이면 끌기만 버리고 참을 준다.
    func cancelDrag() -> Bool {
        if cancelsElsewhere?() == true { return true }
        if marginDrag != nil {
            // 줄을 고르기 전의 자리로 돌아간다.
            if let beforeClick { try? session.select(from: beforeClick.from, to: beforeClick.to) }
            (marginDrag, ignoresDrag) = (nil, true)
            stopHolding()
            refresh(scrollToCaret: false)
            return true
        }
        guard handles.isDragging else { return false }
        handles.cancel(in: self)
        ignoresDrag = true
        stopHolding()
        if let window { point(at: convert(window.mouseLocationOutsideOfEventStream, from: nil), []) }
        return true
    }

    /// 본문 밖에서 끄는 것(눈금자)이 있으면 그 끌기를 버리고 참을 준다. 키는 본문이 받는다.
    var cancelsElsewhere: (() -> Bool)?

    /// 이미 고른 글상자의 안쪽을 끌지 않고 누르기만 했으면 그 글을 고치려는 것이다. 테두리를 누르면 고른 채로 둔다.
    private func enterTextBox(at point: CGPoint) -> Bool {
        let target = pagePoint(point)
        guard let picked = session.context, picked.isObjectPicked, picked.object?.kind == "text_box", !session.selectObject(onPage: target.page, at: target.point) else { return false }
        session.move(toPage: target.page, point: target.point, extending: false)
        refresh(scrollToCaret: false)
        return true
    }

    public override func mouseMoved(with event: NSEvent) { point(at: convert(event.locationInWindow, from: nil), event.modifierFlags) }

    /// ⌘을 누르거나 떼면 포인터를 움직이지 않아도 링크 위의 커서가 바뀐다.
    public override func flagsChanged(with event: NSEvent) {
        super.flagsChanged(with: event)
        guard let window, !handles.isDragging, case let point = convert(window.mouseLocationOutsideOfEventStream, from: nil), visibleRect.contains(point) else { return }
        self.point(at: point, event.modifierFlags)
    }

    private func point(at point: CGPoint, _ modifiers: NSEvent.ModifierFlags) {
        // 위에 뜬 판이 있어도 마우스의 자리는 여기로 온다.
        guard delegate?.pageViewIsCovered(self) != true else {
            hovered = nil
            return
        }
        delegate?.pageView(self, hovers: reviewMarks.isOn ? reviewMarks.place(at: point, in: self) : nil)
        guard pageFrames.contains(where: { $0.contains(point) }) else {
            hovered = nil
            return NSCursor.arrow.set()
        }
        // 누르기와 같은 차례로 본다: 변경의 표시, ⌘과 함께 연 링크, 그다음이 `Press`의 나머지다.
        let press = Press.at(point, extending: modifiers.contains(.shift), in: self).press
        if case .change = press {
            hovered = nil
            return press.cursor.set()
        }
        let target = pagePoint(point)
        let link = session.under(onPage: target.page, at: target.point)?.link
        (link != nil && modifiers.contains(.command) ? NSCursor.pointingHand : press.cursor).set()
        guard link?.at != hovered?.link.at || link == nil else { return }
        hovered = link.map { ($0, point) }
    }

    // MARK: 링크 위

    /// 문서를 연 Return을 아직 떼지 않았다. 되풀이해 오는 것은 이 문서에 친 것이 아니다.
    var ignoresHeldReturn = false

    /// 포인터가 올라간 링크. 잠깐 머물면 주소를 보인다. 누르기 전에 어디로 가는지 알아야 한다.
    var hovered: (link: FieldEntry, at: CGPoint)? {
        didSet {
            guard hovered?.link.at != oldValue?.link.at else { return }
            showsHint = false
            NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(showHint), object: nil)
            if hovered != nil { perform(#selector(showHint), with: nil, afterDelay: 0.4, inModes: [.common]) }
        }
    }
    private var showsHint = false { didSet { if showsHint != oldValue { setNeedsDisplay(visibleRect) } } }
    @objc func showHint() { showsHint = hovered != nil }

    /// 링크의 주소와 여는 법. 주소는 문서에 적힌 그대로라 꾸민 글자를 드러낸다.
    var hint: String? { showsHint ? hovered.map { "\(LinkTarget.text(of: $0.link)) · ⌘누르면 열기" } : nil }

    // MARK: 왼쪽 여백

    /// 여백에서 누른 곳. 끌면 여기부터 지금 자리까지의 줄을 고른다.
    private var marginDrag: (page: Int, point: CGPoint)?

    private func selectFromMargin(_ clicks: Int, _ target: (page: Int, point: CGPoint)) {
        (cellAnchor, dragUnit) = (nil, nil)
        if clicks > 1 {
            session.move(toPage: target.page, point: target.point, extending: false)
            selectParagraph()
            // 누른 채 손이 떨리거나 끌면 문단 단위로 늘린다.
            dragUnit = session.place.map { (3, $0.from, $0.to) }
        } else {
            marginDrag = target
            selectLines(from: target, to: target)
        }
        refresh(scrollToCaret: false)
    }

    private func selectLines(from: (page: Int, point: CGPoint), to: (page: Int, point: CGPoint)) {
        func line(_ own: (page: Int, point: CGPoint)) -> (String, String)? {
            session.move(toPage: own.page, point: own.point, extending: false)
            session.move(.lineStart, extending: false)
            session.move(.lineEnd, extending: true)
            return session.place.map { ($0.from, $0.to) }
        }
        let before = session.place
        guard let first = line(from), let last = line(to) else { return }
        // 본문에서 각주까지처럼 이어 고를 수 없는 곳이면 지금까지 고른 것을 둔다.
        do { try session.select(from: first, through: last) } catch { if let before { try? session.select(from: before.from, to: before.to) } }
    }

    public override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .cursorUpdate, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    public override func mouseExited(with event: NSEvent) {
        hovered = nil
        delegate?.pageView(self, hovers: nil)
    }

    public override func cursorUpdate(with event: NSEvent) { mouseMoved(with: event) }

    // MARK: 칸 끌어 고르기

    /// 쪽 위의 점이 든 칸. 줄과 칸의 번호는 이 쪽에 보이는 경계선에서 센다.
    private func cell(at page: Int, _ point: CGPoint, of table: String? = nil) -> (table: String, row: Int, column: Int)? {
        let tables = handles.geometry(page, self).tables
        // 표 안의 표가 뒤에 온다.
        guard let own = tables.last(where: { table == nil ? $0.contains(point) : $0.table == table }) else { return nil }
        func line(_ borders: [PageGeometry.Border], _ at: CGFloat) -> Int { (borders.dropLast().last { $0.at <= at } ?? borders.first).map { $0.number + 1 } ?? 1 }
        return (own.table, line(own.rows, point.y), line(own.columns, point.x))
    }

    /// 이 점까지 끈 것이 아직 그 표의 칸들을 고르는 것인가. 옆으로는 벗어나도 되지만, 위아래로 벗어나 본문으로 가거나 바깥 표의 칸으로 가면 아니다. 쪽에서 나뉜 표의 조각 사이는 표 안이다.
    private func isInside(_ table: String, on page: Int, _ point: CGPoint) -> Bool {
        func rect(_ page: Int) -> CGRect? { pageFrames.indices.contains(page) ? handles.geometry(page, self).tables.first { $0.table == table }?.rect : nil }
        guard let own = rect(page) else { return false }
        if let around = handles.geometry(page, self).tables.last(where: { $0.contains(point) }), around.table != table { return around.table.hasPrefix(table + "/") }
        let slack: CGFloat = 8
        if point.y < own.minY - slack { return rect(page - 1) != nil }
        return point.y <= own.maxY + slack || rect(page + 1) != nil
    }

    /// ⇧를 누르고 눌러 셀 블록이 되었으면, 누른 칸의 맞은편에 있는 칸. 거기서부터 끈 것으로 보아야 손이 떨려도 블록이 줄지 않는다.
    private func blockAnchor(_ pressed: (table: String, row: Int, column: Int)?, from start: String?) -> (table: String, row: Int, column: Int)? {
        guard let pressed, let context = session.context, context.selected.kind == .cells, context.table == pressed.table, let span = context.selected.cells.flatMap(CellSpan.init) else { return pressed }
        // 누르기 전에 있던 칸이 블록의 모서리면 거기서 늘린 것이다. 합친 칸은 여러 줄에 걸쳐 있어 누른 자리만으로는 어느 쪽 끝인지 모른다.
        func isEnd(_ own: Int, _ range: ClosedRange<Int>) -> Bool { own == range.lowerBound || own == range.upperBound }
        if let start, start.hasPrefix(pressed.table + "/"), let own = CellSpan(String(start.dropFirst(pressed.table.count + 1).prefix { $0 != "/" })), isEnd(own.rows.lowerBound, span.rows), isEnd(own.columns.lowerBound, span.columns) { return (pressed.table, own.rows.lowerBound, own.columns.lowerBound) }
        func far(_ own: Int, _ range: ClosedRange<Int>) -> Int { own == range.upperBound ? range.lowerBound : range.upperBound }
        return (pressed.table, far(pressed.row, span.rows), far(pressed.column, span.columns))
    }

    /// 누른 칸을 벗어나 끌면 그 사이의 칸들을 고른다. 같은 칸 안이거나 표를 벗어났으면 거짓이고, 엔진이 글과 칸 가운데 고른다.
    private func dragCells(to page: Int, _ point: CGPoint) -> Bool {
        guard let from = cellAnchor, isInside(from.table, on: page, point), let to = cell(at: page, point, of: from.table) else { return false }
        guard (from.row, from.column) != (to.row, to.column) || session.context?.selected.kind == .cells else { return false }
        let span = CellSpan(rows: min(from.row, to.row)...max(from.row, to.row), columns: min(from.column, to.column)...max(from.column, to.column))
        return (try? session.selectCells(span.text, of: from.table)) != nil
    }

    /// 두 번이나 세 번 누른 채 끄는 동안 처음 고른 것과 지금 자리의 낱말이나 문단을 함께 고른다. 그냥 끄는 중이면 거짓이다.
    private func dragUnits(to page: Int, _ point: CGPoint) -> Bool {
        guard let first = dragUnit else { return false }
        session.move(toPage: page, point: point, extending: false)
        selectUnit(first.clicks, at: point)
        if let now = session.place { try? session.select(from: (first.from, first.to), through: (now.from, now.to)) }
        return true
    }

    /// 커서 뒤의 글자가 든 낱말을 고른다. `point`를 주면 그 점이 놓인 글자다. 커서는 글자 사이에 서므로 글자의 오른쪽을 눌렀으면 커서 앞의 글자다.
    func selectWord(at point: CGPoint? = nil) {
        let text = NSAttributedString(string: session.paragraphWords)
        guard text.length > 0 else { return }
        let caret = session.caretOffset
        let isBefore = point.map { $0.x < session.caret.rect.minX } ?? false
        // 문단의 처음과 끝에는 그쪽 글자가 없어 반대쪽을 본다. 여백을 눌렀을 때다.
        let (before, after) = (Self.letter(in: text.string, beside: caret, forward: false), Self.letter(in: text.string, beside: caret, forward: true))
        guard let letter = isBefore ? before ?? after : after ?? before else { return }
        session.selectInParagraph(text.doubleClick(at: letter))
    }

    /// `at`에서 그쪽으로 처음 만나는, 보이는 글자의 자리. 보이지 않는 표시는 U+2060이다.
    private static func letter(in text: String, beside at: Int, forward: Bool) -> Int? {
        let text = text as NSString
        var at = at
        while forward ? at < text.length : at > 0 {
            let own = text.rangeOfComposedCharacterSequence(at: forward ? at : at - 1)
            if text.substring(with: own) != "\u{2060}" { return own.location }
            at = forward ? NSMaxRange(own) : own.location
        }
        return nil
    }

    func selectParagraph() { session.selectInParagraph(NSRange(location: 0, length: session.paragraphText.utf16.count)) }

    /// 고르지 않은 곳을 오른쪽 단추로 누르면 거기로 커서를 먼저 옮긴다. 메뉴의 기능은 눌린 곳에서 일어나야 한다.
    public override func menu(for event: NSEvent) -> NSMenu? {
        if delegate?.pageViewHolds(self) == true { return nil }
        window?.makeFirstResponder(self)
        finishComposing()
        delegate?.pageViewStopsKeys(self)
        let point = convert(event.locationInWindow, from: nil)
        let target = pagePoint(point)
        if session.selectObject(onPage: target.page, at: target.point) { refresh(scrollToCaret: false) } else if !session.selectionAreas(on: target.page).contains(where: { viewRect($0).contains(point) }) {
            session.move(toPage: target.page, point: target.point, extending: false)
            refresh(scrollToCaret: false)
        }
        return delegate?.pageView(self, menuFor: event)
    }

    // MARK: 확대

    /// ⌘을 누르고 굴리면 포인터 아래의 글을 제자리에 두고 확대한다. 손을 뗀 뒤에 미끄러지는 것은 받지 않는다.
    public override func scrollWheel(with event: NSEvent) {
        guard event.modifierFlags.contains(.command) else {
            if turns(by: CGPoint(x: event.scrollingDeltaX, y: event.scrollingDeltaY), event.phase, event.momentumPhase, at: event.timestamp) { return }
            return super.scrollWheel(with: event)
        }
        guard event.momentumPhase == [], event.scrollingDeltaY != 0 else { return }
        let by = event.hasPreciseScrollingDeltas ? event.scrollingDeltaY / 200 : event.scrollingDeltaY / 10
        setZoom(zoom * exp(min(max(by, -0.25), 0.25)), around: convert(event.locationInWindow, from: nil))
    }

    /// 트랙패드에서 두 손가락을 벌린다. 손가락 아래의 글이 제자리에 있어야 한다.
    public override func magnify(with event: NSEvent) { setZoom(zoom * (1 + event.magnification), around: convert(event.locationInWindow, from: nil)) }

    /// 두 손가락으로 두 번 두드리면 폭 맞춤과 실제 크기를 오간다.
    public override func smartMagnify(with event: NSEvent) {
        let at = convert(event.locationInWindow, from: nil)
        if fit == .width { setZoom(1, around: at) } else { fit(.width, around: at) }
    }

    /// 창의 크기가 바뀌어도 따라갈 것. 직접 확대하면 풀린다.
    enum Fit: String {
        case none
        /// 종이가 폭을 채운다.
        case width
        /// 쪽(두 쪽 보기면 두 쪽)이 다 보인다.
        case page
    }
    private(set) var fit = Fit.none

    func fit(_ way: Fit, around anchor: CGPoint? = nil) {
        fit = way
        refit(around: anchor)
        delegate?.pageViewDidScrollOrZoom()
    }

    /// 놓인 자리의 크기가 바뀐 뒤에 부른다. 커서가 다른 크기의 쪽으로 옮겨 갈 때마다 바꾸면 읽던 글이 튄다.
    ///
    /// 종이가 커지면서 스크롤 막대가 나타나면 남은 폭이 준다. 그래서 두 번 맞춘다.
    func refit(around anchor: CGPoint? = nil) {
        guard fit != .none else { return }
        for around in [anchor, nil] { applyZoom(fit == .page ? fittingZoom(wholePage: true) : min(fittingZoom(wholePage: false), Self.widest), around: around) }
    }

    /// 넓은 화면을 끝까지 채우면 한 번에 몇 줄밖에 보이지 않는다.
    private static let widest: CGFloat = 2

    /// `anchor`에 있던 글이 화면의 같은 자리에 남게 확대한다. 없으면 커서가 보이면 커서, 아니면 화면 가운데다.
    func setZoom(_ value: CGFloat, around anchor: CGPoint? = nil) {
        let wasFitting = fit != .none
        fit = .none
        applyZoom(value, around: anchor)
        // 배율이 같아도 이제는 창을 따라 바뀌지 않는다.
        if wasFitting { delegate?.pageViewDidScrollOrZoom() }
    }

    private func applyZoom(_ value: CGFloat, around anchor: CGPoint?) {
        let value = min(max(value, Self.zoomRange.lowerBound), Self.zoomRange.upperBound)
        guard value != zoom else { return }
        keep(around: anchor) { zoom = value }
        delegate?.pageViewDidScrollOrZoom()
    }

    /// 읽고 있다고 볼 자리: 커서가 보이면 그 줄, 아니면 화면의 가운데
    private var readingPoint: CGPoint {
        let caret = viewRect(session.caret)
        return CGPoint(x: visibleRect.midX, y: visibleRect.intersects(caret.insetBy(dx: -1, dy: 0)) ? caret.midY : visibleRect.midY)
    }

    /// 쪽들의 자리를 바꾸되, `anchor`에 있던 글은 화면의 같은 자리에 둔다.
    private func keep(around anchor: CGPoint?, _ place: (page: Int, point: CGPoint)? = nil, _ change: () -> Void) {
        let anchor = anchor ?? place.map { viewRect(PagePlace(page: $0.page, rect: CGRect(origin: $0.point, size: .zero))).origin } ?? readingPoint
        let (page, point) = place ?? pagePoint(anchor)
        let offset = CGPoint(x: anchor.x - visibleRect.minX, y: anchor.y - visibleRect.minY)
        change()
        layoutPages()
        let now = viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
        let target = CGPoint(x: max(0, now.x - offset.x), y: max(0, now.y - offset.y))
        // 넘겨 보기에서는 읽던 쪽의 칸이다. 화면의 위끝은 앞 칸에 걸릴 수 있다.
        if cells.isOn {
            turn(to: row(ofPage: page))
            super.scroll(target)
        } else { scroll(target) }
        updateInsertionPoint()
        needsDisplay = true
    }

    /// 커서가 있는 쪽이나 짝을 창에 맞추는 배율. 넘겨 보기면 보고 있는 칸이다.
    func fittingZoom(wholePage: Bool) -> CGFloat {
        let row = cells.isOn ? cells.now : row(ofPage: session.caret.page)
        let sizes = (rows.indices.contains(row) ? rows[row] : 0..<1).map { session.pageSize($0) }
        let size = CGSize(width: sizes.map(\.width).reduce(0, +) * (isSpread && sizes.count == 1 ? 2 : 1), height: sizes.map(\.height).max() ?? 0)
        guard let room = enclosingScrollView?.contentSize, size.width > 0, size.height > 0 else { return zoom }
        let width = (room.width - Self.gap * (isSpread ? 3 : 2)) / size.width
        return wholePage ? min(width, (room.height - Self.gap * 2) / size.height) : width
    }

    func zoomStep(_ way: CGFloat) { setZoom(way > 0 ? zoom * 1.25 : zoom / 1.25) }

    // MARK: 메뉴가 부르는 것

    @objc func undo(_ sender: Any?) {
        if delegate?.pageViewCancelsTrial(self) == true { return }
        inputContext?.discardMarkedText()
        if session.undo() { showTouched() }
    }

    @objc func redo(_ sender: Any?) {
        inputContext?.discardMarkedText()
        if session.redo() { showTouched() }
    }

    /// 작업 기록의 이 줄까지 한 문서로 간다. ⌘Z처럼 조합 중인 글자는 버린다.
    func travel(to id: UInt64) {
        if delegate?.pageViewHolds(self) == true { return }
        inputContext?.discardMarkedText()
        if session.travel(to: id) { showTouched() }
    }

    func restoreDropped(_ id: UInt64) {
        if delegate?.pageViewHolds(self) == true { return }
        finishComposing()
        if session.restoreDropped(id) { showTouched() } else { NSSound.beep() }
    }

    /// 되돌리거나 다시 실행한 뒤에 바뀐 곳을 보인다. 하나라도 이미 보이면 화면을 움직이지 않는다: 보고 있던 것이 달아나면 무엇이 되돌려졌는지 알 수 없다.
    private func showTouched() {
        refresh(scrollToCaret: false, contentChanged: true)
        delegate?.pageViewDidTravel(self)
        // 빈 문단의 네모는 너비가 없어 조금 넓혀야 화면과 겹친다.
        let shown = visiblePages
        let places = session.touched(near: (shown.first ?? 0)...(shown.last ?? 0)).map { viewRect($0).insetBy(dx: -1, dy: 0) }
        if places.isEmpty || places.contains(where: visibleRect.insetBy(dx: 0, dy: 4).intersects) { return }
        // 여러 쪽에 걸친 표라면 처음이 아니라 고치던 칸이다.
        let work = workingPlace
        reveal(places.contains { $0.intersects(work.insetBy(dx: -1, dy: 0)) } ? work : places.first ?? work)
    }
}

extension PageView: NSMenuItemValidation {
    public func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        guard let command = menuItem.representedObject as? MenuCommand else { return true }
        return delegate?.pageView(self, allows: command.id) ?? true
    }
}
