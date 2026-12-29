import AppKit
import DoocomKit
import Testing

@testable import QuickLookPages

/// Finder에 보일 그림. 시스템이 확장을 부르는 길은 `qlmanage`로 따로 본다.
@MainActor
struct QuickLookTests {
    /// 시스템이 주는 것과 같은 그림판에 축소판을 그린다.
    private func thumbnail(_ source: PageSource, limit: CGFloat = 256, scale: CGFloat = 2) throws -> NSBitmapImageRep {
        let size = ThumbnailProvider.fitting(source.size(0), in: CGSize(width: limit, height: limit))
        let context = try #require(CGContext(data: nil, width: Int(size.width * scale), height: Int(size.height * scale), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        context.scaleBy(x: scale, y: scale)
        #expect(ThumbnailProvider.draw(source, in: context))
        return NSBitmapImageRep(cgImage: try #require(context.makeImage()))
    }

    /// 위에서 `rows` 비율만큼의 띠에 있는 어두운 점의 수
    private func ink(_ image: NSBitmapImageRep, rows: ClosedRange<Double> = 0...1) -> Int {
        let range = Int(rows.lowerBound * Double(image.pixelsHigh))..<Int(rows.upperBound * Double(image.pixelsHigh))
        return range.reduce(0) { sum, y in sum + (0..<image.pixelsWide).count { (image.colorAt(x: $0, y: y)?.brightnessComponent ?? 1) < 0.6 } }
    }

    private func save(_ image: NSBitmapImageRep, _ name: String) throws {
        guard let folder = Screen.folder else { return }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try image.representation(using: .png, properties: [:])?.write(to: folder.appending(path: "\(name).png"))
    }

    @Test("축소판은 첫 쪽의 비율 그대로이고 글이 바로 서 있다")
    func page() throws {
        let source = PageSource(fixture("typing.hwpx"))
        #expect(source.reason == nil && source.pageCount == 1)
        let image = try thumbnail(source)
        // A4는 595.28 × 841.86pt라 긴 변 256에 너비 181.0이다.
        #expect((image.pixelsWide, image.pixelsHigh) == (362, 512))
        // make.py의 문서는 위쪽 절반에만 글이 있다.
        #expect(ink(image, rows: 0...0.5) > 100 && ink(image, rows: 0.5...1) == 0)
        try save(image, "훑어보기-축소판")
    }

    /// 시스템은 축소판을 주 스레드가 아닌 곳에서 그리게 한다(2026-12-25에 Finder가 부른 확장이 여기서 죽었다).
    @Test("다른 스레드에서 그리게 해도 그린다")
    func background() async throws {
        let drawing = ThumbnailProvider.drawing(PageSource(fixture("typing.hwpx")))
        nonisolated(unsafe) let context = try #require(CGContext(data: nil, width: 181, height: 256, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        let isDrawn = await withCheckedContinuation { done in
            DispatchQueue.global().async { done.resume(returning: drawing(context)) }
        }
        #expect(isDrawn)
        #expect(ink(NSBitmapImageRep(cgImage: try #require(context.makeImage()))) > 20)
    }

    @Test("암호 문서와 깨진 문서와 다른 파일은 까닭을 적은 쪽을 보인다")
    func notices() throws {
        let folder = try temporaryFolder()
        let whole = try Data(contentsOf: fixture("typing.hwpx"))
        try whole.prefix(whole.count / 2).write(to: folder.appending(path: "깨짐.hwpx"))
        try Data("한글 문서가 아니다".utf8).write(to: folder.appending(path: "가짜.hwp"))
        try Data().write(to: folder.appending(path: "빔.hwp"))
        for (url, word) in [(fixture("locked.hwpx"), "암호가 걸린"), (folder.appending(path: "깨짐.hwpx"), "손상"), (folder.appending(path: "가짜.hwp"), "한글 문서(hwp, hwpx)가 아닙니다"), (folder.appending(path: "빔.hwp"), "한글 문서"), (folder.appending(path: "없음.hwp"), "읽을 수 없")] {
            let source = PageSource(url)
            #expect(source.pageCount == 1 && source.reason?.contains(word) == true, "\(url.lastPathComponent): \(source.reason ?? "까닭이 없다")")
            let image = try thumbnail(source)
            #expect(ink(image, rows: 0.2...0.45) > 100, "그림이 없다")
            #expect(ink(image, rows: 0.45...0.7) > 50, "글이 없다")
            try save(image, "훑어보기-\(url.deletingPathExtension().lastPathComponent)")
        }
    }

    @Test("훑어보기 창은 너비에 맞춰 쪽을 늘어놓고, 보이는 쪽만 그린다")
    func preview() throws {
        let controller = PreviewController()
        var answered = false
        controller.preparePreviewOfFile(at: fixture("typing.hwpx")) { answered = $0 == nil }
        #expect(answered)
        let scroll = try #require(controller.view.subviews.first as? NSScrollView)
        let stack = try #require(scroll.documentView)
        #expect(stack.frame.width == scroll.contentSize.width && stack.frame.height > stack.frame.width)
        let image = try Screen.shoot(controller.view, "훑어보기-창", scale: 1)
        #expect(ink(image) > 500)
        controller.view.setFrameSize(NSSize(width: 400, height: 500))
        #expect(stack.frame.width == scroll.contentSize.width && stack.frame.width <= 400)
    }

    @Test("훑어보기는 첫 쪽의 글을 준다")
    func quickLook() throws {
        let stack = PageStack(PageSource(fixture("typing.hwpx")), width: 600)
        let first = try EngineSession(opening: fixture("typing.hwpx")).paragraphs(onPages: 0...0).map(\.text).first { !$0.replacing("\u{FFFC}", with: "").isEmpty }
        let text = try #require(stack.accessibilityValue() as? String)
        let expected = try #require(first).replacing("\u{FFFC}", with: "")
        #expect(stack.isAccessibilityElement() && text.contains(expected))
        #expect(PageStack(PageSource(fixture("locked.hwpx")), width: 600).accessibilityLabel()?.contains("암호가 걸린 문서입니다") == true)
    }
}
