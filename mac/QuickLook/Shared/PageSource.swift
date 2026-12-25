import AppKit

// 확장은 DoocomKit의 소스를 함께 한 모듈로 컴파일하고, 시험은 따로 만든 모듈을 가져온다.
#if canImport(DoocomKit)
import DoocomKit
#endif

/// 훑어보기가 보일 쪽들. 열지 못한 문서면 까닭을 적은 쪽 하나다.
@MainActor
final class PageSource {
    private enum Content {
        case document(EngineSession)
        case notice(Notice)
    }

    private struct Notice {
        let symbol: String
        let title: String
        let detail: String
    }

    private let content: Content

    init(_ url: URL) {
        do {
            let session = try EngineSession(opening: url)
            content = session.pageCount > 0 ? .document(session) : .notice(Notice(symbol: "doc", title: "빈 문서입니다", detail: "보일 쪽이 없습니다."))
        } catch is PasswordNeeded {
            content = .notice(Notice(symbol: "lock.fill", title: "암호가 걸린 문서입니다", detail: "문서를 열고 암호를 넣으면 볼 수 있습니다."))
        } catch {
            content = .notice(Notice(symbol: "exclamationmark.triangle", title: "미리 볼 수 없는 문서입니다", detail: error.localizedDescription))
        }
    }

    var pageCount: Int { if case .document(let session) = content { session.pageCount } else { 1 } }

    /// 열지 못한 까닭. 보일 문서가 있으면 `nil`이다.
    var reason: String? { if case .notice(let notice) = content { "\(notice.title). \(notice.detail)" } else { nil } }

    /// 그 쪽의 글. 화면을 읽어 주는 기능이 쓴다. 표와 그림의 자리는 빈칸으로 둔다.
    func text(_ page: Int) -> String {
        guard case .document(let session) = content else { return "" }
        return session.paragraphs(onPages: page...page).map { $0.text.replacingOccurrences(of: "\u{FFFC}", with: " ").trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }.joined(separator: "\n")
    }

    /// 쪽의 크기(포인트). 까닭을 적은 쪽은 A4다.
    func size(_ page: Int) -> CGSize { if case .document(let session) = content { session.pageSize(page) } else { CGSize(width: 595, height: 842) } }

    /// 흰 종이와 내용을 그린다. 원점은 쪽의 왼쪽 위이고 y는 아래로 커진다.
    func draw(_ page: Int, in context: CGContext) {
        context.setFillColor(.white)
        context.fill(CGRect(origin: .zero, size: size(page)))
        switch content {
        case .document(let session): session.draw(page: page, in: context)
        case .notice(let notice): draw(notice, in: context)
        }
    }

    /// 축소판에서도 무엇인지 알 수 있게 그림을 크게 둔다. 종이가 늘 희므로 색도 화면의 밝기를 따르지 않는다.
    private func draw(_ notice: Notice, in context: CGContext) {
        let saved = NSGraphicsContext.current
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: true)
        defer { NSGraphicsContext.current = saved }
        let page = size(0)
        let gray = NSColor(white: 0.45, alpha: 1)
        let look = NSImage.SymbolConfiguration(pointSize: 130, weight: .regular).applying(.init(paletteColors: [gray]))
        if let symbol = NSImage(systemSymbolName: notice.symbol, accessibilityDescription: nil)?.withSymbolConfiguration(look) {
            let place = CGRect(x: (page.width - symbol.size.width) / 2, y: 300 - symbol.size.height / 2, width: symbol.size.width, height: symbol.size.height)
            symbol.draw(in: place, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
        let style = NSMutableParagraphStyle()
        style.alignment = .center
        for (text, font, color, top) in [(notice.title, NSFont.systemFont(ofSize: 30, weight: .semibold), NSColor(white: 0.15, alpha: 1), 410.0), (notice.detail, .systemFont(ofSize: 17), gray, 460)] {
            (text as NSString).draw(in: CGRect(x: 50, y: top, width: page.width - 100, height: 200), withAttributes: [.font: font, .foregroundColor: color, .paragraphStyle: style])
        }
    }
}
