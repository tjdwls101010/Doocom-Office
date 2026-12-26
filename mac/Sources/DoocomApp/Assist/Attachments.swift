import AppKit
import DesignSystem
import DoocomKit
import PDFKit
import Quartz
import UniformTypeIdentifiers

/// 붙일 파일을 읽는 일. 엔진이 모르는 것(PDF, 엔진이 받지 않는 그림)은 여기서 글이나 PNG로 바꾼다.
enum AttachmentReader {
    static func read(_ url: URL) throws -> AssistAttachment {
        let kind = UTType(filenameExtension: url.pathExtension)
        if kind?.conforms(to: .pdf) == true { return try readPDF(url) }
        // iPhone의 사진(HEIC)이나 TIFF는 AI가 받지 못한다.
        if let kind, kind.conforms(to: .image), ![UTType.png, .jpeg, .gif, .webP].contains(where: kind.conforms) {
            guard let (data, suffix) = portable(try Data(contentsOf: url)) else { throw EngineError(reason: "그림을 열지 못했습니다") }
            return try AssistAttachment(opening: keep(data, named: "\(url.deletingPathExtension().lastPathComponent).\(suffix)"))
        }
        return try AssistAttachment(opening: url)
    }

    /// 글은 PDFKit이 뽑는다. 글이 없으면(훑어 만든 PDF) 붙이지 않고 그렇다고 말한다.
    private static func readPDF(_ url: URL) throws -> AssistAttachment {
        guard let pdf = PDFDocument(url: url) else { throw EngineError(reason: "PDF를 열지 못했습니다") }
        let texts = (0..<pdf.pageCount).map { pdf.page(at: $0)?.string ?? "" }
        let pages = texts.enumerated().map { "[\($0 + 1)쪽]\n\($1)" }
        guard texts.contains(where: { !$0.allSatisfy(\.isWhitespace) }) else { throw EngineError(reason: "글이 들어 있지 않은 PDF입니다. 쪽을 그림으로 저장해 붙여 주세요") }
        return try AssistAttachment(opening: url, text: pages.joined(separator: "\n\n"))
    }

    /// AI가 받는 꼴. 글자가 든 화면은 PNG가 또렷하지만, 사진은 PNG로 바꾸면 몇 MB짜리도 붙일 수 있는 크기(20MB)를 넘는다.
    private static func portable(_ data: Data) -> (data: Data, suffix: String)? {
        guard let image = NSBitmapImageRep(data: data), let png = image.representation(using: .png, properties: [:]) else { return nil }
        guard png.count > 8_000_000, let photo = image.representation(using: .jpeg, properties: [.compressionFactor: 0.85]) else { return (png, "png") }
        return (photo, "jpg")
    }

    static func png(_ data: Data) -> Data? { NSBitmapImageRep(data: data)?.representation(using: .png, properties: [:]) }

    /// 클립보드의 그림처럼 파일이 아닌 것을 임시 폴더에 둔다. 앱이 꺼지면 시스템이 치운다.
    static func keep(_ picture: Data, named name: String) throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appending(path: "assist-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let url = folder.appending(path: name)
        try picture.write(to: url)
        return url
    }

    /// 클립보드에 파일은 없고 그림만 있으면(화면을 찍은 것) 그 그림
    @MainActor
    static func picture(on board: NSPasteboard) -> Data? {
        guard hasPicture(on: board), let type = board.availableType(from: [.png, .tiff]) else { return nil }
        return board.data(forType: type).flatMap(png)
    }

    /// 그림을 풀지 않고 있는지만 본다. 메뉴를 열 때마다 묻는다.
    static func hasPicture(on board: NSPasteboard) -> Bool { board.availableType(from: [.string]) == nil && board.availableType(from: [.png, .tiff]) != nil }
}

/// 이름 옆에 놓을 그림. 그림 파일이면 그 그림의 축소판, 아니면 Finder에 보이는 아이콘이다. 아이콘은 따로 두지 않고 macOS에서 빌린다.
@MainActor
enum FileMark {
    /// 파일이 있으면 그 파일의 것이고(사람이 바꾼 아이콘도 있다), 없으면 이름의 확장자가 뜻하는 종류의 것이다.
    static func painter(_ file: URL?, name: String) -> @MainActor (_ dark: Bool) -> NSImage? {
        let kind = UTType(filenameExtension: (name as NSString).pathExtension) ?? .data
        let own = file.flatMap { FileManager.default.fileExists(atPath: $0.path) ? $0 : nil }
        let image = own.flatMap { kind.conforms(to: .image) ? thumbnail($0) : nil } ?? own.map { NSWorkspace.shared.icon(forFile: $0.path) } ?? NSWorkspace.shared.icon(for: kind)
        return { _ in image }
    }

    /// 가운데를 네모로 잘라 모서리를 둥글린 것
    private static func thumbnail(_ url: URL) -> NSImage? {
        let options = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: 96] as CFDictionary
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil), let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options) else { return nil }
        let side = CGFloat(min(image.width, image.height))
        return NSImage(size: NSSize(width: 32, height: 32), flipped: false) { rect in
            NSBezierPath(roundedRect: rect, xRadius: 6, yRadius: 6).addClip()
            let scale = rect.width / side
            let size = CGSize(width: CGFloat(image.width) * scale, height: CGFloat(image.height) * scale)
            NSGraphicsContext.current?.cgContext.draw(image, in: CGRect(x: rect.midX - size.width / 2, y: rect.midY - size.height / 2, width: size.width, height: size.height))
            return true
        }
    }
}

/// 붙인 자료를 크게 본다. Finder에서 스페이스를 눌렀을 때의 창이고, 그림뿐 아니라 PDF와 한글 문서도 보인다.
@MainActor
final class Previewer: NSObject, @preconcurrency QLPreviewPanelDataSource {
    static let shared = Previewer()
    /// 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var open: ([URL], Int) -> Void = { files, index in
        guard let panel = QLPreviewPanel.shared() else { return }
        shared.files = files
        panel.makeKeyAndOrderFront(nil)
        // 응답 사슬에서 맡을 이를 찾지 못했을 때도 보이게 한다.
        panel.dataSource = shared
        panel.reloadData()
        panel.currentPreviewItemIndex = index
    }

    private(set) var files: [URL] = []
    func numberOfPreviewItems(in panel: QLPreviewPanel!) -> Int { files.count }
    func previewPanel(_ panel: QLPreviewPanel!, previewItemAt index: Int) -> (any QLPreviewItem)! { files.indices.contains(index) ? files[index] as NSURL : nil }
}

extension AssistPanel {
    override func acceptsPreviewPanelControl(_ panel: QLPreviewPanel!) -> Bool { true }
    override func beginPreviewPanelControl(_ panel: QLPreviewPanel!) { panel.dataSource = Previewer.shared }
    override func endPreviewPanelControl(_ panel: QLPreviewPanel!) { panel.dataSource = nil }
}

/// 누르면 크게 보이고, 그 안의 ×로 뗀다. 둘 다 Tab으로 닿는다.
extension Chip: HoldsStops {}
