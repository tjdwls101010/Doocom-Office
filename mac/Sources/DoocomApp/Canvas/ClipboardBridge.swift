import AppKit
import UniformTypeIdentifiers
import DoocomKit

/// 클립보드에서 쓰는 것만
@MainActor
protocol ClipboardBoard: AnyObject {
    func clear()
    func put(_ text: String, _ type: NSPasteboard.PasteboardType)
    func text(_ type: NSPasteboard.PasteboardType) -> String?
    /// 그림이 들어 있으면 PNG로
    var png: Data? { get }
    /// Finder에서 복사한 파일들
    var files: [URL] { get }
}

extension ClipboardBoard { var files: [URL] { [] } }

extension NSPasteboard: ClipboardBoard {
    func clear() { clearContents() }
    func put(_ text: String, _ type: PasteboardType) { setString(text, forType: type) }
    func text(_ type: PasteboardType) -> String? { string(forType: type) }
    var png: Data? { data(forType: .png) ?? data(forType: .tiff).flatMap { NSBitmapImageRep(data: $0)?.representation(using: .png, properties: [:]) } }
    var files: [URL] { (readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL]) ?? [] }
}

/// 붙이는 순간의 클립보드. 내용이 나중에 바뀌어도 그대로다.
@MainActor
final class KeptBoard: ClipboardBoard {
    private var texts: [NSPasteboard.PasteboardType: String] = [:]
    private(set) var png: Data?
    private(set) var files: [URL]

    init(_ board: ClipboardBoard) {
        for type in [ClipboardBridge.native, .html, .string] { texts[type] = board.text(type) }
        (png, files) = (board.png, board.files)
    }

    func clear() { (texts, png, files) = ([:], nil, []) }
    func put(_ text: String, _ type: NSPasteboard.PasteboardType) { texts[type] = text }
    func text(_ type: NSPasteboard.PasteboardType) -> String? { texts[type] }
}

/// macOS의 클립보드와 엔진의 붙이기 명령 사이
@MainActor
enum ClipboardBridge {
    /// 붙인 글이 따를 모양. `keep`과 `match`는 `text.paste`의 `style`이다.
    enum Look: String, CaseIterable {
        case keep, match, text

        var title: String {
            switch self {
            case .keep: "원래 모양대로"
            case .match: "지금 모양에 맞추기"
            case .text: "글자만"
            }
        }
    }

    fileprivate static let native = NSPasteboard.PasteboardType("\(Brand.current.bundleId).fragment")

    static func write(_ content: ClipboardContent, to board: ClipboardBoard) {
        board.clear()
        board.put(content.native, native)
        board.put(content.html, .html)
        board.put(content.text, .string)
    }

    /// 클립보드에 든 것을 `text.paste`의 인자로. 여럿이면 엔진이 모양을 가장 많이 지키는 것을 고른다. 붙일 것이 없으면 `nil`이다.
    static func read(_ board: ClipboardBoard, look: Look) -> [String: JSONValue]? {
        var out: [String: JSONValue] = [:]
        out["text"] = board.text(.string).map(JSONValue.string)
        if look != .text {
            let png = board.files.isEmpty ? board.png : pictures(board.files).first
            out["native"] = board.text(native).map(JSONValue.string)
            // 브라우저에서 복사한 그림은 주소만 적은 HTML과 함께 온다. 주소로는 그림을 넣을 수 없다.
            out["html"] = board.text(.html).flatMap { png != nil && holdsOnlyPicture($0) ? nil : .string($0) }
            out["image"] = png.map { .string($0.base64EncodedString()) }
        }
        guard !out.isEmpty else { return nil }
        if look != .text { out["style"] = .string(look.rawValue) }
        return out
    }

    /// 붙이는 명령. 그림 파일이 여럿이면 차례로 넣고 되돌리기 한 번으로 묶는다.
    static func call(_ board: ClipboardBoard, look: Look) -> EngineCall? {
        guard let own = read(board, look: look) else { return nil }
        let images = look == .text ? [] : pictures(board.files).map { JSONValue.string($0.base64EncodedString()) }
        guard images.count > 1, let last = images.last else { return EngineCall(.textPaste, with: own) }
        return EngineCall([.textPaste]) { state in
            // 같은 자리에 넣는 것은 앞에 넣은 것의 앞에 놓인다. 마지막 것으로 고른 글을 바꾸고, 뒤에서부터 넣는다.
            let at = JSONValue.string(state.place.to)
            return [(.textPaste, own.merging(["image": last]) { $1 })] + images.dropLast().reversed().map { (.textPaste, ["from": at, "to": at, "image": $0]) }
        }
    }

    /// Finder에서 복사한 것이 모두 그림이면 그 그림들. 하나라도 아니면 없다. 파일과 함께 온 그림은 아이콘이라 쓰지 않는다.
    private static func pictures(_ files: [URL]) -> [Data] {
        let own = files.compactMap { url -> Data? in
            guard let kind = UTType(filenameExtension: url.pathExtension), kind.conforms(to: .image), let data = try? Data(contentsOf: url), let image = NSBitmapImageRep(data: data) else { return nil }
            // 문서에 그대로 담을 수 있는 갈래가 아니면(HEIC) 옮겨 담는다.
            return [.png, .jpeg, .gif, .bmp].contains(where: kind.conforms) ? data : image.representation(using: .png, properties: [:])
        }
        return own.count == files.count ? own : []
    }

    /// 글도 표도 없이 그림만 가리키는 HTML인가
    private static func holdsOnlyPicture(_ html: String) -> Bool {
        let has = { (name: String) in html.range(of: "<\(name)\\b", options: [.regularExpression, .caseInsensitive]) != nil }
        guard has("img"), !has("table") else { return false }
        let hidden = "(?s)<!--.*?-->|<(style|script|title)\\b.*?</\\1\\s*>|<[^>]*>|&nbsp;|&#160;|\\s"
        return html.replacingOccurrences(of: hidden, with: "", options: [.regularExpression, .caseInsensitive]).isEmpty
    }
}
