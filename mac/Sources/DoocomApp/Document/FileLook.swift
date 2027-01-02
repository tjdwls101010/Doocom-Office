import AppKit
import QuickLookThumbnailing

/// 파일을 열지 않고 보이는 일
@MainActor
enum FileLook {
    /// 시험은 Finder를 띄우지 않고 이것을 바꾼다.
    static var reveal: (URL) -> Void = { NSWorkspace.shared.activateFileViewerSelecting([$0]) }

    /// 첫 쪽의 그림. 우리의 훑어보기 확장이 다른 프로세스에서 그리고 시스템이 기억하므로 첫 화면이 문서를 열지 않는다. 그리지 못하면 부르지 않는다.
    static var picture: (URL, CGSize, @escaping @MainActor (NSImage) -> Void) -> Void = { url, size, done in
        let request = QLThumbnailGenerator.Request(fileAt: url, size: size, scale: 2, representationTypes: .thumbnail)
        Task { @MainActor in
            if let own = try? await QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { done(own.nsImage) }
        }
    }
}
