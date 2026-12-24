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

/// macOS의 클립보드와 엔진의 붙이기 명령 사이
@MainActor
enum ClipboardBridge {
    /// 붙인 글이 따를 모양
    enum Look: String, CaseIterable {
        case source, match, text

        var title: String {
            switch self {
            case .source: "원래 모양대로"
            case .match: "지금 모양에 맞추기"
            case .text: "글자만"
            }
        }
    }

    private static let native = NSPasteboard.PasteboardType("\(Brand.current.bundleId).fragment")

    static func write(_ content: ClipboardContent, to board: ClipboardBoard) {
        board.clear()
        board.put(content.native, native)
        board.put(content.html, .html)
        board.put(content.text, .string)
    }

    /// 붙일 것 가운데 모양을 가장 많이 지키는 하나를 `clipboard.paste`의 인자로
    static func read(_ board: ClipboardBoard, look: Look) -> [String: JSONValue]? {
        let own: [String: JSONValue]
        if look != .text, let text = board.text(native) { own = ["native": .string(text)] }
        else if look != .text, let text = board.text(.html) { own = ["html": .string(text)] }
        else if let text = board.text(.string) { own = ["text": .string(text)] }
        else if let image = board.png { own = ["png": .string(image.base64EncodedString())] }
        else { return nil }
        return own.merging(["look": .string(look.rawValue)]) { $1 }
    }
}
