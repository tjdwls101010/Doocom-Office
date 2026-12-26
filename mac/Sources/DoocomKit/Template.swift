import CDoocom
import CoreGraphics
import Foundation

/// 앱에 든 템플릿 하나
public struct Template: Decodable, Equatable, Sendable {
    public let key: String
    public let name: String
    /// 언제 쓰는지 한 줄
    public let about: String
    /// 무엇이 들어 있는지. 그림을 보지 못하는 사람에게 읽어 준다.
    public let parts: String
    public let group: String

    /// 갤러리에 놓이는 차례다.
    public static let all: [Template] = JSONValue(parsing: takeString(doocom_templates()) ?? "").decoded([Template].self) ?? []
}

/// 미리 보려고 연 템플릿. 문서를 열고 쪽을 나누는 일은 뒤에서 하고, 그리는 일은 화면이 한다.
@MainActor
public final class TemplatePreview {
    public let session: EngineSession
    /// 첫 쪽의 작은 그림
    public let picture: CGImage?

    private init(_ made: Made) { (session, picture) = (EngineSession(handed: made.raw), made.picture) }

    /// 만든 스레드에서 화면의 스레드로 한 번 건너간다.
    private struct Made: @unchecked Sendable {
        let raw: OpaquePointer
        let picture: CGImage?
    }

    /// 한 번에 하나씩만 만든다. 다섯을 한꺼번에 만들면 창이 뜨는 동안 다른 일이 밀린다.
    private nonisolated static let queue = DispatchQueue(label: "templates", qos: .userInitiated)

    /// `height`는 작은 그림의 높이(픽셀)다. 만들지 못하면 `done`을 부르지 않는다.
    public static func load(_ template: Template, height: Int, done: @escaping @MainActor (TemplatePreview) -> Void) {
        let key = template.key
        queue.async {
            guard let raw = try? EngineSession.made("hwpx", key) else { return }
            _ = doocom_page_count(raw)
            let made = Made(raw: raw, picture: drawFirst(raw, height: height))
            // 메뉴가 펼쳐져 있거나 창이 떠 있어도 받는다.
            RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated { done(TemplatePreview(made)) } }
        }
    }

    private nonisolated static func drawFirst(_ raw: OpaquePointer, height: Int) -> CGImage? {
        let size = doocom_page_size(raw, 0)
        guard size.height > 0, let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        let scale = CGFloat(height) / size.height
        let width = Int((size.width * scale).rounded())
        guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        context.setFillColor(gray: 1, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        context.translateBy(x: 0, y: CGFloat(height))
        context.scaleBy(x: scale, y: -scale)
        doocom_draw_page(raw, 0, Unmanaged.passUnretained(context).toOpaque())
        // 흰 종이가 밝은 목록에 묻히지 않게 둘레를 긋는다.
        context.setStrokeColor(gray: 0, alpha: 0.2)
        context.stroke(CGRect(x: 0, y: 0, width: size.width, height: size.height), width: 4 / scale)
        return context.makeImage()
    }
}

/// 쓰는 일의 어디쯤인 문서인가. 뜻은 엔진의 `Stage`에 있다.
public enum DocumentStage: String, Decodable, Sendable { case blank, template, form, written }

/// 템플릿에서 온 문서에서 아직 채우지 않은 곳들
public struct Unfilled: Decodable, Equatable, Sendable {
    public let template: String
    public let count: Int
    /// 문서의 차례다. 누름틀이면 글자 자리(`@`)까지, 안내 문장이면 문단까지의 주소다.
    public let places: [String]
    /// 보기로 넣은 줄이 남은 표와, 보기로 넣은 차트
    public let samples: [String]

    public init(template: String, count: Int, places: [String], samples: [String]) { (self.template, self.count, self.places, self.samples) = (template, count, places, samples) }
}

extension EngineSession {
    public var unfilled: Unfilled? { ask("unfilled") }

    /// 첫 채울 자리로 커서를 옮긴다. `selecting`이면 안내하는 글을 골라, 바로 친 글이 그것을 대신한다. 빈 누름틀은 고르지 않아도 그렇다.
    @discardableResult
    public func goToFirstUnfilled(selecting: Bool) -> Bool { doocom_go_to_first_unfilled(raw, selecting) }
}
