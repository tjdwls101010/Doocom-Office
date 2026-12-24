import CDoocom
import CoreGraphics
import Foundation

/// 엔진이 말한 실패의 이유. 그대로 사용자에게 보여 줄 수 있는 문장이다.
public struct EngineError: LocalizedError {
    public let reason: String
    public var errorDescription: String? { reason }
}

/// 암호를 받아 다시 열면 열릴 수 있다.
public struct PasswordNeeded: Error {
    public let reason: String
}

/// 쪽 위의 네모. 좌표는 쪽의 왼쪽 위에서 잰 포인트다.
public struct PagePlace: Equatable, Sendable {
    public let page: Int
    public let rect: CGRect

    public init(page: Int, rect: CGRect) { (self.page, self.rect) = (page, rect) }
}

/// 창이 보여 줄 상태
public struct EngineState: Decodable, Equatable, Sendable {
    public var modified: Bool
    public var canUndo: Bool
    public var canRedo: Bool
    /// 커서가 있는 쪽. 1부터 센다.
    public var page: Int
    public var pages: Int
    public var characters: Int

    public init(modified: Bool = false, canUndo: Bool = false, canRedo: Bool = false, page: Int = 1, pages: Int = 1, characters: Int = 0) {
        (self.modified, self.canUndo, self.canRedo) = (modified, canUndo, canRedo)
        (self.page, self.pages, self.characters) = (page, pages, characters)
    }
}

public enum Motion {
    case left, right, up, down, lineStart, lineEnd, documentStart, documentEnd

    fileprivate var raw: DoocomMotion {
        switch self {
        case .left: DoocomMotion_Left
        case .right: DoocomMotion_Right
        case .up: DoocomMotion_Up
        case .down: DoocomMotion_Down
        case .lineStart: DoocomMotion_LineStart
        case .lineEnd: DoocomMotion_LineEnd
        case .documentStart: DoocomMotion_DocumentStart
        case .documentEnd: DoocomMotion_DocumentEnd
        }
    }
}

/// 연 문서 하나. C 함수는 이 모듈에서만 부른다.
@MainActor
public final class EngineSession {
    let raw: OpaquePointer

    /// 성진: 엔진에 새 문서를 만드는 입구가 없다. 생기면 ffi에 `doocom_new`를 더하고 이것을 지운다(REQUIRES.md).
    public static let canCreate = false

    /// 암호가 없거나 틀렸으면 `PasswordNeeded`를 던진다.
    public init(opening url: URL, password: String? = nil) throws {
        var error: UnsafeMutablePointer<CChar>?
        var needsPassword = false
        guard let raw = doocom_open(url.path, password, &error, &needsPassword) else {
            let reason = takeString(error) ?? "문서를 열지 못했다"
            if needsPassword { throw PasswordNeeded(reason: reason) }
            throw EngineError(reason: reason)
        }
        self.raw = raw
    }

    isolated deinit {
        doocom_close(raw)
    }

    // MARK: 편집

    /// 확정된 글자를 넣는다. `time`은 이벤트의 시각이다.
    public func type(_ text: String, at time: TimeInterval) throws {
        try check(doocom_type_text(raw, text, time))
    }

    /// 커서가 있는 문단의 한 범위를 바꿔 친다. 입력기가 방금 넣은 글자를 고쳐 넣는 것이라, 앞서 친 것과 한 번에 되돌려진다.
    public func type(_ text: String, over range: NSRange, at time: TimeInterval) throws {
        try check(doocom_type_over(raw, UInt(range.location), UInt(NSMaxRange(range)), text, time))
    }

    /// 조합 중인 글자를 바꾼다. 빈 글이면 조합을 버린다.
    public func setComposing(_ text: String, at time: TimeInterval) throws {
        try check(doocom_set_composing(raw, text, time))
    }

    public func commitComposing() {
        doocom_commit_composing(raw)
    }

    /// 조합 중인 글자의 길이(UTF-16 단위). 조합 중이 아니면 0이다.
    public var composingLength: Int { Int(doocom_composing_length(raw)) }

    public func delete(forward: Bool) throws {
        try check(doocom_delete(raw, forward))
    }

    @discardableResult
    public func undo() -> Bool { doocom_undo(raw) }

    @discardableResult
    public func redo() -> Bool { doocom_redo(raw) }

    /// 등록된 명령을 실행하고 결과를 준다.
    @discardableResult
    public func run(_ command: String, _ params: [String: JSONValue]) throws -> JSONValue {
        let answer = JSONValue(parsing: takeString(doocom_command(raw, command, JSONValue.object(params).text)) ?? "")
        if let reason = answer["error"]?.string { throw EngineError(reason: reason) }
        return answer
    }

    // MARK: 커서와 선택

    public func move(_ motion: Motion, extending: Bool) {
        doocom_move(raw, motion.raw, extending)
    }

    public func move(toPage page: Int, point: CGPoint, extending: Bool) {
        doocom_move_to_point(raw, UInt(page), point.x, point.y, extending)
    }

    public func selectAll() {
        doocom_select_all(raw)
    }

    /// 커서가 있는 문단의 글. 컨트롤은 U+FFFC 한 글자다.
    public var paragraphText: String {
        takeString(doocom_paragraph_text(raw)) ?? ""
    }

    /// 커서가 있는 문단에서 고른 범위(UTF-16 단위)
    public var paragraphSelection: NSRange {
        let range = doocom_paragraph_selection(raw)
        return NSRange(location: Int(range.start), length: Int(range.end - range.start))
    }

    public func selectInParagraph(_ range: NSRange) {
        doocom_select_in_paragraph(raw, UInt(range.location), UInt(NSMaxRange(range)))
    }

    public var caret: PagePlace { PagePlace(doocom_caret(raw)) }
    public var selectionAreas: [PagePlace] { areas(composing: false) }
    public var composingAreas: [PagePlace] { areas(composing: true) }

    private func areas(composing: Bool) -> [PagePlace] {
        let count = doocom_selection_rects(raw, composing, nil, 0)
        guard count > 0 else { return [] }
        var places = [DoocomPlace](repeating: DoocomPlace(), count: Int(count))
        _ = doocom_selection_rects(raw, composing, &places, count)
        return places.map(PagePlace.init)
    }

    // MARK: 쪽

    public var pageCount: Int { Int(doocom_page_count(raw)) }

    public func pageSize(_ page: Int) -> CGSize {
        let size = doocom_page_size(raw, UInt(page))
        return CGSize(width: size.width, height: size.height)
    }

    /// 쪽의 내용을 그린다. 원점은 쪽의 왼쪽 위, y는 아래로, 단위는 포인트여야 한다.
    public func draw(page: Int, in context: CGContext) {
        doocom_draw_page(raw, UInt(page), Unmanaged.passUnretained(context).toOpaque())
    }

    public var state: EngineState? {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try? decoder.decode(EngineState.self, from: Data((takeString(doocom_state(raw)) ?? "").utf8))
    }

    // MARK: 저장

    public enum SaveResult: Equatable {
        case saved
        /// 저장됐지만 그 순간 다른 프로그램도 저장했다. 알려야 할 말이 들어 있다.
        case savedWithConflict(String)
        /// 잃는 것이 있어 저장하지 않았다. 사용자가 허락하면 `allowingLoss`로 다시 부른다.
        case wouldLose(String)
    }

    /// 연 파일에, 또는 `url`에 저장한다. `url`에 저장하면 이후로는 그 파일을 편집한다.
    public func save(to url: URL? = nil, allowingLoss: Bool = false) throws -> SaveResult {
        var raw: UnsafeMutablePointer<CChar>?
        let result = doocom_save(self.raw, url?.path, allowingLoss, &raw)
        let reason = takeString(raw) ?? ""
        switch result {
        case DoocomSaved_Saved: return .saved
        case DoocomSaved_SavedWithConflict: return .savedWithConflict(reason)
        case DoocomSaved_WouldLose: return .wouldLose(reason)
        default: throw EngineError(reason: reason)
        }
    }

    func check(_ error: UnsafeMutablePointer<CChar>?) throws {
        if let reason = takeString(error) { throw EngineError(reason: reason) }
    }
}

/// 이름과 고지문. 원본은 brand.toml이다.
public struct Brand: Decodable, Sendable {
    public let name: String
    public let bundleId: String
    public let version: String
    public let repository: String
    public let hancomNotice: String
    public let independenceNotice: String

    public static let current: Brand = {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        guard let brand = try? decoder.decode(Brand.self, from: Data((takeString(doocom_brand()) ?? "").utf8)) else {
            fatalError("brand.toml의 내용이 Brand와 맞지 않는다")
        }
        return brand
    }()
}

extension PagePlace {
    fileprivate init(_ place: DoocomPlace) {
        let r = place.rect
        self.init(page: Int(place.page), rect: CGRect(x: r.x, y: r.y, width: r.width, height: r.height))
    }
}

/// 엔진이 준 문자열을 받고 돌려준다.
func takeString(_ raw: UnsafeMutablePointer<CChar>?) -> String? {
    guard let raw else { return nil }
    defer { doocom_string_free(raw) }
    return String(cString: raw)
}
