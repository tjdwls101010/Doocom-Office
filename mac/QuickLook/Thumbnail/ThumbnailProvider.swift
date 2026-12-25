import AppKit
import QuickLookThumbnailing

/// Finder의 아이콘 자리에 보일 첫 쪽
@objc(ThumbnailProvider)
final class ThumbnailProvider: QLThumbnailProvider {
    /// 요청은 아무 스레드에서나 온다. 엔진의 세션은 한 스레드에서만 쓰므로 주 스레드에서 모두 한다.
    override func provideThumbnail(for request: QLFileThumbnailRequest, _ handler: @escaping (QLThumbnailReply?, (any Error)?) -> Void) {
        let (url, limit) = (request.fileURL, request.maximumSize)
        nonisolated(unsafe) let done = handler
        DispatchQueue.main.async {
            let source = PageSource(url)
            let size = Self.fitting(source.size(0), in: limit)
            // 그리는 때는 시스템이 정한다. 그때까지 문서를 쥐고 있는다.
            nonisolated(unsafe) let reply = QLThumbnailReply(contextSize: size) { context in
                let paint = { MainActor.assumeIsolated { Self.draw(source, in: context) } }
                return Thread.isMainThread ? paint() : DispatchQueue.main.sync(execute: paint)
            }
            done(reply, nil)
        }
    }

    /// 쪽의 비율을 지키며 `limit`에 꼭 맞춘 크기
    static func fitting(_ page: CGSize, in limit: CGSize) -> CGSize {
        let scale = min(limit.width / max(page.width, 1), limit.height / max(page.height, 1))
        return CGSize(width: max(page.width * scale, 1), height: max(page.height * scale, 1))
    }

    /// 그림판 전체에 첫 쪽을 채운다. 레티나 배율이 이미 걸려 있는지는 문서에 없어 그림판에게 묻는다.
    @MainActor
    static func draw(_ source: PageSource, in context: CGContext) -> Bool {
        let whole = context.convertToUserSpace(CGRect(x: 0, y: 0, width: context.width, height: context.height))
        let page = source.size(0)
        context.translateBy(x: whole.minX, y: whole.maxY)
        context.scaleBy(x: whole.width / max(page.width, 1), y: -whole.height / max(page.height, 1))
        source.draw(0, in: context)
        return true
    }
}
