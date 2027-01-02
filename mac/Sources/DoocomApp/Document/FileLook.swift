import AppKit
import QuickLookThumbnailing

/// 파일을 열지 않고 보이는 일
@MainActor
enum FileLook {
    /// 시험은 Finder를 띄우지 않고 이것을 바꾼다.
    static var reveal: ([URL]) -> Void = { NSWorkspace.shared.activateFileViewerSelecting($0) }

    /// 첫 쪽의 그림. 우리의 훑어보기 확장이 다른 프로세스에서 그리고 시스템이 기억하므로 홈이 문서를 열지 않는다. 그리지 못하면 부르지 않는다. 돌려준 것을 부르면 그만둔다.
    static var picture: (URL, CGSize, @escaping @MainActor (NSImage) -> Void) -> @MainActor () -> Void = { url, size, done in
        let request = QLThumbnailGenerator.Request(fileAt: url, size: size, scale: 2, representationTypes: .thumbnail)
        // 그만둔 것은 오류로 온다.
        QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { own, _ in
            guard let image = own?.nsImage else { return }
            DispatchQueue.main.async { done(image) }
        }
        return { QLThumbnailGenerator.shared.cancel(request) }
    }
}
