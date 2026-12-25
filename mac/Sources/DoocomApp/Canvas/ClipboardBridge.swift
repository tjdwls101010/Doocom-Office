import AppKit
import DoocomKit

/// 클립보드에서 쓰는 것만
@MainActor
protocol ClipboardBoard: AnyObject {
    func clear()
    func put(_ text: String, _ type: NSPasteboard.PasteboardType)
    func text(_ type: NSPasteboard.PasteboardType) -> String?
    /// 그림이 들어 있으면 PNG로
    var png: Data? { get }
}

extension NSPasteboard: ClipboardBoard {
    func clear() { clearContents() }
    func put(_ text: String, _ type: PasteboardType) { setString(text, forType: type) }
    func text(_ type: PasteboardType) -> String? { string(forType: type) }
    var png: Data? { data(forType: .png) ?? data(forType: .tiff).flatMap { NSBitmapImageRep(data: $0)?.representation(using: .png, properties: [:]) } }
}

/// 붙이는 순간의 클립보드. 내용이 나중에 바뀌어도 그대로다.
@MainActor
final class KeptBoard: ClipboardBoard {
    private var texts: [NSPasteboard.PasteboardType: String] = [:]
    private(set) var png: Data?

    init(_ board: ClipboardBoard) {
        for type in [ClipboardBridge.native, .html, .string] { texts[type] = board.text(type) }
        png = board.png
    }

    func clear() { (texts, png) = ([:], nil) }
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
            out["native"] = board.text(native).map(JSONValue.string)
            out["html"] = board.text(.html).map(JSONValue.string)
            out["image"] = board.png.map { .string($0.base64EncodedString()) }
        }
        guard !out.isEmpty else { return nil }
        if look != .text { out["style"] = .string(look.rawValue) }
        return out
    }
}
