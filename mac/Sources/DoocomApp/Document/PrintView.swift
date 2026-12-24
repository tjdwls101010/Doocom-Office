import AppKit
import DoocomKit

/// 인쇄할 쪽들. 화면과 같은 그리기 코드를 쓰고, 종이마다 한 쪽씩 놓는다.
@MainActor
final class PrintView: NSView {
    private let session: EngineSession

    static func operation(for session: EngineSession, title: String) -> NSPrintOperation {
        let info = NSPrintInfo()
        let size = session.pageSize(0)
        info.paperSize = size
        info.orientation = size.width > size.height ? .landscape : .portrait
        (info.topMargin, info.bottomMargin, info.leftMargin, info.rightMargin) = (0, 0, 0, 0)
        (info.horizontalPagination, info.verticalPagination) = (.fit, .automatic)
        let operation = NSPrintOperation(view: PrintView(session), printInfo: info)
        operation.jobTitle = title
        return operation
    }

    init(_ session: EngineSession) {
        self.session = session
        super.init(frame: Self.extent(of: session))
    }

    /// 모든 쪽을 세로로 이은 크기. 초기화 안에 적으면 최적화할 때 Swift 6.3.3 컴파일러가 죽는다.
    private static func extent(of session: EngineSession) -> CGRect {
        var size = CGSize.zero
        for page in 0..<session.pageCount {
            let own = session.pageSize(page)
            size = CGSize(width: max(size.width, own.width), height: size.height + own.height)
        }
        return CGRect(origin: .zero, size: size)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func knowsPageRange(_ range: NSRangePointer) -> Bool {
        range.pointee = NSRange(location: 1, length: session.pageCount)
        return true
    }

    override func rectForPage(_ page: Int) -> NSRect {
        let top = (0..<page - 1).reduce(0) { $0 + session.pageSize($1).height }
        return CGRect(origin: CGPoint(x: 0, y: top), size: session.pageSize(page - 1))
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        for page in 1...max(1, session.pageCount) where rectForPage(page).intersects(dirtyRect) {
            context.saveGState()
            context.translateBy(x: 0, y: rectForPage(page).minY)
            session.draw(page: page - 1, in: context)
            context.restoreGState()
        }
    }
}
