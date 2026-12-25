import AppKit
import DoocomKit

/// 인쇄할 쪽들. PDF로 내보낸 것과 같은 쪽이고, 종이마다 한 쪽씩 놓는다. 인쇄 창의 미리보기도 이것을 그린다.
///
/// 종이는 인쇄 창에서 바뀔 수 있고 한 문서에 가로와 세로, 큰 쪽과 작은 쪽이 섞일 수 있다. AppKit은 종이의 방향을 쪽마다 바꾸지 못하므로, 방향이 다른 쪽은 돌리고 종이보다 큰 쪽은 줄여서 놓는다.
@MainActor
final class PrintView: NSView {
    private let pages: PrintedPages
    private var paper: CGSize
    /// 인쇄 창에서 고른 배율. 그리는 것은 AppKit이 이만큼 키우거나 줄인다.
    private var scaling: CGFloat = 1

    /// `usual`은 이 사람이 쓰는 프린터와 그 설정이다. 종이는 문서의 것에서 시작한다.
    static func operation(for session: EngineSession, title: String, usual: NSPrintInfo = .shared) -> NSPrintOperation {
        // 고친 것이 다음 인쇄와 다른 앱에 남지 않게 베껴 쓴다.
        let info = usual.copy() as? NSPrintInfo ?? NSPrintInfo()
        // 앞서 다른 문서에 쓴 배율로 시작하면 안 된다.
        info.scalingFactor = 1
        let view = PrintView(session)
        let size = view.pages.size(0)
        info.paperSize = size
        info.orientation = size.width > size.height ? .landscape : .portrait
        (info.topMargin, info.bottomMargin, info.leftMargin, info.rightMargin) = (0, 0, 0, 0)
        let operation = NSPrintOperation(view: view, printInfo: info)
        operation.jobTitle = title
        // 종이의 크기와 방향과 배율을 인쇄 창에서 고른다. 그리는 쪽은 셋을 모두 따른다.
        operation.printPanel.options.formUnion([.showsPaperSize, .showsOrientation, .showsScaling])
        return operation
    }

    init(_ session: EngineSession) {
        pages = session.printed()
        paper = pages.size(0)
        super.init(frame: .zero)
        setFrameSize(extent)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    /// 종이 한 장이 이 화면에서 차지하는 크기
    private var slot: CGSize { CGSize(width: paper.width / scaling, height: paper.height / scaling) }
    private var extent: CGSize { CGSize(width: slot.width, height: slot.height * CGFloat(pages.count)) }

    /// 인쇄 창이 닫힌 뒤에 불린다. 고른 종이와 배율은 이때 정해진다.
    override func knowsPageRange(_ range: NSRangePointer) -> Bool {
        if let info = NSPrintOperation.current?.printInfo { (paper, scaling) = (info.paperSize, max(info.scalingFactor, 0.01)) }
        setFrameSize(extent)
        range.pointee = NSRange(location: 1, length: pages.count)
        return true
    }

    override func rectForPage(_ page: Int) -> NSRect { CGRect(origin: CGPoint(x: 0, y: CGFloat(page - 1) * slot.height), size: slot) }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        for page in 1...max(1, pages.count) where rectForPage(page).intersects(dirtyRect) {
            let place = rectForPage(page)
            context.saveGState()
            context.clip(to: place)
            context.translateBy(x: place.minX, y: place.minY)
            context.concatenate(Self.placing(pages.size(page - 1), on: paper))
            pages.draw(page: page - 1, in: context)
            context.restoreGState()
        }
    }

    /// 쪽의 좌표를 종이의 좌표로. 남는 자리는 고르게 나누고, 작은 쪽을 키우지는 않는다.
    static func placing(_ page: CGSize, on paper: CGSize) -> CGAffineTransform {
        let isTurned = (page.width > page.height) != (paper.width > paper.height)
        let shown = isTurned ? CGSize(width: page.height, height: page.width) : page
        let fit = min(paper.width / shown.width, paper.height / shown.height)
        // 종이의 크기는 프린터가 정수로 말하기도 한다. 그 차이로 글자 크기를 바꾸지 않는다.
        let scale = fit > 0.995 ? 1 : fit
        let own = CGAffineTransform(scaleX: scale, y: scale).concatenating(CGAffineTransform(translationX: (paper.width - shown.width * scale) / 2, y: (paper.height - shown.height * scale) / 2))
        return isTurned ? CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: page.height, ty: 0).concatenating(own) : own
    }
}
