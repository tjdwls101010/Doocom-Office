import AppKit
import DesignSystem
import DoocomKit
import PDFKit
import Quartz
import UniformTypeIdentifiers

/// 붙일 파일을 읽는 일. 엔진이 모르는 것(PDF, 엔진이 받지 않는 그림)은 여기서 글이나 PNG로 바꾼다.
enum AttachmentReader {
    /// 폴더인가. Finder가 파일 하나로 보이는 꾸러미는 아니다.
    static func isFolder(_ url: URL) -> Bool {
        let own = try? url.resourceValues(forKeys: [.isDirectoryKey, .isPackageKey])
        return own?.isDirectory == true && own?.isPackage != true
    }

    /// 폴더의 파일은 엔진이 읽는다. PDF의 글과 AI가 받지 않는 그림만 여기서 바꾼다.
    /// 앱에서 한 번만 한다. 폴더를 읽는 다른 스레드가 쓰는 동안 바꾸지 않는다.
    static let foldersAreReady: Void = {
        // 엔진은 파일 하나에서 4MB까지만 쥔다. 수천 쪽의 글을 다 뽑아 넘기고 버리지 않는다.
        AssistFolder.readPDF = { data in PDFDocument(data: data).flatMap { text($0, most: 5 << 20) } }
        AssistFolder.portable = { try? portable($0).data }
    }()

    /// 이 대화에서 이미 쓰는 이름과, 그것이 원래 어느 파일이었는가
    struct Named: Equatable, Sendable { let name, original: String }

    /// 읽은 것과, 크게 볼 때 열 파일
    struct Read: Sendable { let file: AssistAttachment; let url: URL }

    /// `taken`은 이 대화에서 이미 쓰는 이름들이다. 형식을 바꾸면 이름도 바뀌어, 다른 파일의 이름과 겹칠 수 있다.
    static func read(_ url: URL, taken: [Named] = []) throws -> Read {
        let kind = UTType(filenameExtension: url.pathExtension)
        if kind?.conforms(to: .pdf) == true { return Read(file: try readPDF(url), url: url) }
        let original = url.lastPathComponent
        // iPhone의 사진(HEIC)이나 TIFF는 AI가 받지 못하고, WebP는 문서에 넣지 못한다. 웹에서 받은 그림은 이름만 jpg인 WebP이기도 해서 내용으로 가린다.
        if let kind, kind.conforms(to: .image), ![UTType.png, .jpeg, .gif].contains(where: (inside(url) ?? kind).conforms) {
            let (data, suffix) = try portable(try Data(contentsOf: url))
            return Read(file: try open(data, named: name(original, as: suffix, taken: taken)), url: url)
        }
        let own = name(original, as: url.pathExtension, taken: taken)
        guard own != original else { return Read(file: try AssistAttachment(opening: url), url: url) }
        return Read(file: try open(try Data(contentsOf: url), named: own), url: url)
    }

    /// 그림 파일의 진짜 형식
    private static func inside(_ url: URL) -> UTType? {
        CGImageSourceCreateWithURL(url as CFURL, nil).flatMap(CGImageSourceGetType).flatMap { UTType($0 as String) }
    }

    /// 다른 이름이나 꼴로 바꾼 것을 엔진에 준다. 엔진은 파일로만 받으므로 잠깐 두었다가 바로 지운다.
    private static func open(_ data: Data, named name: String) throws -> AssistAttachment {
        let own = try keep(data, named: name)
        defer { forget(own) }
        return try AssistAttachment(opening: own)
    }

    /// AI가 부를 이름. 같은 파일이면 앞에서 쓰던 이름이고, 다른 파일이 이미 쓰는 이름이면 원래의 형식을 덧붙인다: `로고 (webp).png`
    static func name(_ original: String, as suffix: String, taken: [Named]) -> String {
        if let own = taken.first(where: { $0.original == original }) { return own.name }
        let (stem, old) = ((original as NSString).deletingPathExtension, (original as NSString).pathExtension)
        let plain = suffix == old ? original : "\(stem).\(suffix)"
        func isFree(_ name: String) -> Bool { !taken.contains { $0.name == name } }
        if isFree(plain) { return plain }
        let marked = (1...).lazy.map { "\(stem) (\(old)\($0 == 1 ? "" : " \($0)")).\(suffix)" }
        return marked.first(where: isFree) ?? plain
    }

    /// 글은 PDFKit이 뽑는다. 글이 없으면(훑어 만든 PDF) 붙이지 않고 그렇다고 말한다.
    private static func readPDF(_ url: URL) throws -> AssistAttachment {
        guard let pdf = PDFDocument(url: url) else { throw EngineError(reason: "PDF를 열 수 없습니다") }
        guard let text = text(pdf) else { throw EngineError(reason: "글이 들어 있지 않은 PDF입니다. 쪽을 그림으로 저장해 붙여 주세요") }
        return try AssistAttachment(opening: url, text: text)
    }

    /// `most`는 뽑을 글의 바이트다. 넘으면 그 쪽에서 멈춘다.
    private static func text(_ pdf: PDFDocument, most: Int = .max) -> String? {
        var (texts, length): ([String], Int) = ([], 0)
        for at in 0..<pdf.pageCount where length < most {
            texts.append(autoreleasepool { pdf.page(at: at)?.string ?? "" })
            length += texts[texts.count - 1].utf8.count
        }
        guard texts.contains(where: { !$0.allSatisfy(\.isWhitespace) }) else { return nil }
        return texts.enumerated().map { "[\($0 + 1)쪽]\n\($1)" }.joined(separator: "\n\n")
    }

    /// 엔진이 받는 가장 큰 파일
    private static let largest = 20 << 20

    /// AI가 받고 문서에도 넣을 수 있는 꼴. 글자가 든 화면은 PNG가 또렷하지만, 사진은 PNG로 바꾸면 몇 MB짜리도 붙일 수 있는 크기(20MB)를 넘는다. 투명한 곳이 있으면 JPEG가 그것을 까맣게 만들므로 늘 PNG다. 움직이는 그림은 첫 장면이다.
    static func portable(_ data: Data) throws -> (data: Data, suffix: String) {
        guard let image = NSBitmapImageRep(data: data), let png = image.representation(using: .png, properties: [:]) else { throw EngineError(reason: "그림을 열 수 없습니다") }
        if png.count <= 8_000_000 { return (png, "png") }
        if isClear(image) {
            guard png.count <= largest else { throw EngineError(reason: "투명한 곳이 있는 그림이라 PNG로 바꿨더니 20MB를 넘습니다. 크기를 줄여 붙여 주세요") }
            return (png, "png")
        }
        guard let photo = image.representation(using: .jpeg, properties: [.compressionFactor: 0.85]) else { return (png, "png") }
        return (photo, "jpg")
    }

    /// 투명한 점이 있는가. 투명도를 적을 자리만 있고 모두 불투명한 그림이 많아, 점을 본다.
    private static func isClear(_ image: NSBitmapImageRep) -> Bool {
        guard image.hasAlpha, let own = image.cgImage else { return false }
        let (width, height) = (own.width, own.height)
        var alpha = [UInt8](repeating: 0, count: width * height)
        return alpha.withUnsafeMutableBytes { room in
            guard let context = CGContext(data: room.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.alphaOnly.rawValue) else { return true }
            context.draw(own, in: CGRect(x: 0, y: 0, width: width, height: height))
            return room.contains { $0 < 255 }
        }
    }

    static func png(_ data: Data) -> Data? { NSBitmapImageRep(data: data)?.representation(using: .png, properties: [:]) }

    /// 클립보드의 그림처럼 파일이 아닌 것을 임시 폴더에 둔다. 다 쓰면 `forget`으로 지운다.
    static func keep(_ picture: Data, named name: String) throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appending(path: "assist-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let url = folder.appending(path: name)
        try picture.write(to: url)
        return url
    }

    /// `keep`이 둔 것이면 지운다. 사람의 파일은 건드리지 않는다.
    static func forget(_ url: URL) {
        let folder = url.deletingLastPathComponent()
        guard folder.lastPathComponent.hasPrefix("assist-"), folder.deletingLastPathComponent().standardizedFileURL == FileManager.default.temporaryDirectory.standardizedFileURL else { return }
        try? FileManager.default.removeItem(at: folder)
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
