import CDoocom
import CoreGraphics
import Foundation

/// 인쇄하거나 그림으로 내보낼 쪽들. PDF로 내보낸 것과 같고, 화면에만 보이는 것이 빠져 쪽수가 화면과 다를 수 있다. 뒤에 문서를 고쳐도 그대로다. 어느 스레드에서 써도 되고, 한 번에 하나씩만 한다.
public final class PrintedPages: @unchecked Sendable {
    private let raw: OpaquePointer?
    private let lock = NSLock()

    fileprivate init(_ raw: OpaquePointer?) { self.raw = raw }
    deinit { doocom_printed_free(raw) }

    public var count: Int { raw.map { Int(doocom_printed_count($0)) } ?? 0 }

    public func size(_ page: Int) -> CGSize {
        guard let raw else { return .zero }
        let size = doocom_printed_size(raw, UInt(page))
        return CGSize(width: size.width, height: size.height)
    }

    /// 쪽(0부터)의 내용을 그린다. 원점은 쪽의 왼쪽 위, y는 아래로, 단위는 포인트여야 한다.
    public func draw(page: Int, in context: CGContext) {
        guard let raw else { return }
        lock.withLock { doocom_printed_draw(raw, UInt(page), Unmanaged.passUnretained(context).toOpaque()) }
    }

    /// 쪽 하나(0부터)를 PNG로. `dpi`는 1인치의 점 수다.
    public func exportPNG(page: Int, dpi: Double, to url: URL) throws {
        guard let raw else { throw EngineError(reason: "쪽을 나누는 중 내부 오류가 발생했다") }
        if let reason = lock.withLock({ takeString(doocom_printed_png(raw, UInt(page), dpi, url.path)) }) { throw EngineError(reason: reason) }
    }

    /// 진행을 받을 곳. C의 함수는 붙잡은 것을 가질 수 없어 이것을 건너간다.
    private final class Listener {
        let goesOn: (Int, Int) -> Bool
        var isStopped = false
        init(_ goesOn: @escaping (Int, Int) -> Bool) { self.goesOn = goesOn }
    }

    /// 모든 쪽을 PDF 하나로. 쪽마다 그린 수와 모든 수로 `goesOn`을 부르고, 거짓을 주면 파일을 만들지 않고 `CancellationError`를 던진다.
    public func exportPDF(to url: URL, goesOn: @escaping (_ done: Int, _ count: Int) -> Bool = { _, _ in true }) throws {
        guard let raw else { throw EngineError(reason: "쪽을 나누는 중 내부 오류가 발생했다") }
        let listener = Listener(goesOn)
        let reason = lock.withLock {
            takeString(doocom_printed_pdf(raw, url.path, { done, count, user in
                guard let user else { return true }
                let own = Unmanaged<Listener>.fromOpaque(user).takeUnretainedValue()
                own.isStopped = !own.goesOn(Int(done), Int(count))
                return !own.isStopped
            }, Unmanaged.passUnretained(listener).toOpaque()))
        }
        if listener.isStopped { throw CancellationError() }
        if let reason { throw EngineError(reason: reason) }
    }
}

extension EngineSession {
    /// 지금 문서를 인쇄할 쪽들. 조합 중인 글자는 확정된다.
    public func printed() -> PrintedPages { PrintedPages(doocom_printed(raw)) }
}
