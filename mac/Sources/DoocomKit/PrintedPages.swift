import CDoocom
import CoreGraphics
import Foundation

/// 인쇄하거나 그림으로 내보낼 쪽들. PDF로 내보낸 것과 같고, 화면에만 보이는 것이 빠져 쪽수가 화면과 다를 수 있다. 뒤에 문서를 고쳐도 그대로다.
@MainActor
public final class PrintedPages {
    private let raw: OpaquePointer?

    fileprivate init(_ raw: OpaquePointer?) { self.raw = raw }
    isolated deinit { doocom_printed_free(raw) }

    public var count: Int { raw.map { Int(doocom_printed_count($0)) } ?? 0 }

    public func size(_ page: Int) -> CGSize {
        guard let raw else { return .zero }
        let size = doocom_printed_size(raw, UInt(page))
        return CGSize(width: size.width, height: size.height)
    }

    /// 쪽(0부터)의 내용을 그린다. 원점은 쪽의 왼쪽 위, y는 아래로, 단위는 포인트여야 한다.
    public func draw(page: Int, in context: CGContext) {
        if let raw { doocom_printed_draw(raw, UInt(page), Unmanaged.passUnretained(context).toOpaque()) }
    }

    /// 쪽 하나(0부터)를 PNG로. `dpi`는 1인치의 점 수다.
    public func exportPNG(page: Int, dpi: Double, to url: URL) throws {
        guard let raw else { throw EngineError(reason: "쪽을 나누는 중 내부 오류가 났다") }
        if let reason = takeString(doocom_printed_png(raw, UInt(page), dpi, url.path)) { throw EngineError(reason: reason) }
    }
}

extension EngineSession {
    /// 지금 문서를 인쇄할 쪽들. 조합 중인 글자는 확정된다.
    public func printed() -> PrintedPages { PrintedPages(doocom_printed(raw)) }
}
