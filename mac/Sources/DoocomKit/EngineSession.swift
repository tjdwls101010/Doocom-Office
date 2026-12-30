import CDoocom
import CoreGraphics
import Foundation

/// 엔진이 말한 실패의 이유. 사용자에게는 `localizedDescription`을 보인다.
public struct EngineError: LocalizedError {
    public let reason: String
    public init(reason: String) { self.reason = reason }
    public var errorDescription: String? { Wording.forPeople(reason) }
}

/// 그 자리에는 저장하지 못했지만 다른 이름으로는 할 수 있다. 고친 것은 그대로 남아 있다.
public struct SaveBlocked: LocalizedError {
    public enum Cause: Sendable {
        /// 연 뒤에 다른 프로그램이 파일을 바꿨다.
        case changedOutside
        /// 읽기 전용이거나 쓸 권한이 없다.
        case notWritable
    }

    public let cause: Cause
    public let reason: String
    public init(cause: Cause, reason: String) { (self.cause, self.reason) = (cause, reason) }
    public var errorDescription: String? { Wording.forPeople(reason) }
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
    /// 되돌리거나 다시 실행할 일의 이름
    public var undoName: String?
    public var redoName: String?
    /// 작업 기록에서 이전 시점으로 가 있는 동안 그 뒤에 있는 줄의 수. ⌘Z로 돌아간 것이면 0이다.
    public var leftBehind = 0
    /// 커서가 있는 쪽. 1부터 센다.
    public var page: Int
    public var pages: Int
    /// 표, 글상자, 주석의 글까지 센 글자 수
    public var characters: Int
    /// 배포용 문서면 거짓이다. 읽을 수만 있다.
    public var editable: Bool
    public var lock = Lock.none

    /// 파일의 암호와, 저장하면 그것이 어떻게 되는가
    public enum Lock: String, Decodable, Sendable {
        case none, locked, willLock = "will_lock", willUnlock = "will_unlock", willChange = "will_change"
    }

    public init(modified: Bool = false, canUndo: Bool = false, canRedo: Bool = false, page: Int = 1, pages: Int = 1, characters: Int = 0, editable: Bool = true) {
        (self.modified, self.canUndo, self.canRedo) = (modified, canUndo, canRedo)
        (self.page, self.pages, self.characters, self.editable) = (page, pages, characters, editable)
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

/// 견주려고 읽기만 하는 다른 파일. 다른 스레드에서 열어도 된다. 만든 뒤로는 아무도 고치지 않는다.
public final class OtherFile: @unchecked Sendable {
    let raw: OpaquePointer

    /// 암호가 없거나 틀렸으면 `PasswordNeeded`를 던진다.
    public init(opening url: URL, password: String? = nil) throws {
        var error: UnsafeMutablePointer<CChar>?
        var needsPassword = false
        guard let raw = doocom_open(url.path, password, &error, &needsPassword) else {
            let reason = takeString(error) ?? "문서를 열 수 없다"
            throw needsPassword ? PasswordNeeded(reason: reason) : EngineError(reason: reason) as Error
        }
        self.raw = raw
    }

    deinit { doocom_close(raw) }
}

/// 연 문서 하나. C 함수는 이 모듈에서만 부른다.
@MainActor
public final class EngineSession {
    let raw: OpaquePointer
    /// `styles`의 마지막 답과 그것을 푼 것
    var knownStyles: (answer: String, styles: [StyleInfo]) = ("", [])

    /// 암호가 없거나 틀렸으면 `PasswordNeeded`를 던진다.
    public convenience init(opening url: URL, password: String? = nil) throws {
        try self.init { doocom_open(url.path, password, $0, $1) }
    }

    init(_ open: (_ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>, _ needsPassword: UnsafeMutablePointer<Bool>) -> OpaquePointer?) throws {
        var error: UnsafeMutablePointer<CChar>?
        var needsPassword = false
        guard let raw = open(&error, &needsPassword) else {
            let reason = takeString(error) ?? "문서를 열 수 없다"
            if needsPassword { throw PasswordNeeded(reason: reason) }
            throw EngineError(reason: reason)
        }
        self.raw = raw
    }

    /// 빈 문서. `format`(`hwpx`, `hwp`)은 처음 저장할 때의 형식이다.
    ///
    /// `template`(`Template.key`)을 주면 그 템플릿으로 시작한 문서다. 이것도 고치지 않은 문서이고 되돌릴 것이 없다.
    public init(newDocument format: String, template: String? = nil) throws { raw = try Self.made(format, template) }

    /// 다른 스레드에서 만든 것을 받는다. 이 뒤로는 여기서만 쓴다.
    init(handed raw: OpaquePointer) { self.raw = raw }

    nonisolated static func made(_ format: String, _ template: String?) throws -> OpaquePointer {
        var error: UnsafeMutablePointer<CChar>?
        guard let raw = doocom_new(format, template, &error) else { throw EngineError(reason: takeString(error) ?? "새 문서를 생성할 수 없다") }
        return raw
    }

    /// 지금 내용과 같은, 저장한 적 없는 새 문서. `original`은 그대로다.
    public init(duplicating original: EngineSession) throws {
        guard let raw = doocom_duplicate(original.raw) else { throw EngineError(reason: "문서를 복제할 수 없다") }
        self.raw = raw
    }

    /// 지금까지 한 준비를 이 문서의 처음 모습으로 삼는다. 되돌릴 것이 없고, 고치지 않은 문서가 된다.
    public func startHere() { doocom_start_here(raw) }

    isolated deinit {
        doocom_close(raw)
    }

    // MARK: 편집

    /// 확정된 글자를 넣는다. `time`은 이벤트의 시각이다.
    public func type(_ text: String, at time: TimeInterval) throws {
        try check(doocom_type_text(raw, text, time))
    }

    /// 커서가 있는 문단의 한 범위를 바꿔 친다. 입력기가 방금 넣은 글자를 고쳐 넣는 것이라, 앞서 친 것과 한 번에 되돌려진다. 지우기 글쇠로 자모를 뺀 것이면 이어 지운 것과 함께다.
    public func type(_ text: String, over range: NSRange, at time: TimeInterval, isErasing: Bool) throws {
        try check(doocom_type_over(raw, UInt(range.location), UInt(NSMaxRange(range)), text, time, isErasing))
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

    public func delete(forward: Bool, at time: TimeInterval) throws {
        try check(doocom_delete(raw, forward, time))
    }

    /// 낱말이나 줄을 지우는 글쇠가 커서를 옮기며 고른 글을 지운다. 그 사이에 달린 떠 있는 개체는 남긴다.
    public func deletePassed() throws { try check(doocom_delete_passed(raw)) }

    @discardableResult
    public func undo() -> Bool { doocom_undo(raw) }

    @discardableResult
    public func redo() -> Bool { doocom_redo(raw) }

    // MARK: 작업 기록

    /// 작업 기록이 달라질 때마다 달라지는 수
    public var historyVersion: UInt64 { doocom_history_version(raw) }

    public var history: HistoryList { JSONValue(parsing: takeString(doocom_history(raw)) ?? "").decoded(HistoryList.self) ?? HistoryList(steps: [], dropped: []) }

    /// 그 줄에서 한 일. 배치를 묻으므로 보이는 줄에서만 부른다.
    public func historyDetail(_ id: UInt64) -> HistoryDetail? { JSONValue(parsing: takeString(doocom_history_detail(raw, id)) ?? "").decoded(HistoryDetail.self) }

    /// 그 줄까지 한 문서로 간다. 이미 거기면 거짓이다.
    public func travel(to id: UInt64) -> Bool { doocom_travel(raw, id) }

    /// 버린 작업을 되살린다. 새 기록이 되어 다시 되돌릴 수 있다.
    public func restoreDropped(_ id: UInt64) -> Bool { doocom_restore_dropped(raw, id) }

    /// 견줄 지난 때
    public enum Past: Equatable, Sendable {
        /// 작업 기록의 줄. 0이면 처음의 문서다.
        case step(UInt64)
        /// 마지막으로 저장한 때
        case saved
    }

    /// 지금 문서를 지난 때와 견주기 시작한다. 문서는 그대로다. 없는 때면 거짓이다.
    public func compare(with past: Past) -> Bool {
        switch past {
        case .step(let id): doocom_compare(raw, id, false)
        case .saved: doocom_compare(raw, 0, true)
        }
    }

    /// 지금 문서를 다른 파일과 견주기 시작한다. 보기만 한다.
    public func compare(with file: OtherFile) { doocom_compare_file(raw, file.raw) }

    public func endComparing() { doocom_end_comparing(raw) }

    /// 견주어 찾은 곳을 그때의 것으로 되돌린다. 되돌리기 한 번이다. 그사이 없어진 곳이면 거짓이고, 얽혀 있어 못 하면 까닭을 던진다.
    public func revertCompared(_ spot: ReviewSpot) throws -> Bool {
        let answer = JSONValue(parsing: takeString(doocom_revert_compared(raw, JSONValue.array(spot.ids.map { .number(Double($0)) }).text)) ?? "")
        if let reason = answer["error"]?.string { throw EngineError(reason: reason) }
        return answer["done"]?.number.map { $0 > 0 } ?? false
    }

    /// 명령들을 되돌리기 한 번으로 실행하고 결과를 준다. 하나라도 실패하면 아무것도 바뀌지 않는다. `name`은 되돌리기가 말할 이름이고, 없으면 엔진이 첫 명령의 이름을 쓴다.
    @discardableResult
    public func run(_ operations: [EngineOperation], named name: String? = nil) throws -> JSONValue {
        let answer = JSONValue(parsing: takeString(doocom_run(raw, JSONValue.array(operations.map(\.json)).text, name)) ?? "")
        if let reason = answer["error"]?.string { throw EngineError(reason: reason) }
        return answer
    }

    // MARK: 바로 보기

    /// 끝낼 때까지 다른 편집과 되돌리기는 거절된다. `name`은 받았을 때 되돌리기가 말할 이름이다. 시작하지 못했으면 거짓이다.
    public func beginTrial(named name: String) -> Bool { doocom_trial_begin(raw, name) }

    /// 시작할 때의 문서에 입힌 모습을 보인다. 앞의 시도는 버리고, 실패하면 남긴다.
    @discardableResult
    public func tryOut(_ operations: [EngineOperation]) throws -> JSONValue {
        let answer = JSONValue(parsing: takeString(doocom_trial_run(raw, JSONValue.array(operations.map(\.json)).text)) ?? "")
        if let reason = answer["error"]?.string { throw EngineError(reason: reason) }
        return answer
    }

    /// 고른 글이 없을 때 이어 칠 글의 모양을 시도한다.
    public func tryTyping(_ set: JSONValue) throws { try check(doocom_trial_typing(raw, set.text)) }

    /// 받으면 보이는 것을 되돌리기 한 번으로 남기고, 아니면 시작하기 전으로 돌아간다. 문서가 바뀌었으면 참이다.
    @discardableResult
    public func endTrial(accepting: Bool) -> Bool { doocom_trial_end(raw, accepting) }

    // MARK: 이어 칠 모양

    /// 고른 글 없이 글자 모양을 바꾼다. 커서를 옮기기 전에 이어서 치는 글이 이 모양을 갖는다.
    public func setTypingFormat(_ set: JSONValue) throws { try check(doocom_set_typing_format(raw, set.text)) }

    // MARK: 커서와 선택

    public func move(_ motion: Motion, extending: Bool) {
        doocom_move(raw, motion.raw, extending)
    }

    public func move(toPage page: Int, point: CGPoint, extending: Bool) {
        doocom_move_to_point(raw, UInt(page), point.x, point.y, extending)
    }

    /// 화면에 보이는 쪽을 알린다. 머리말처럼 쪽마다 되풀이하는 글에 들어갈 때 여기서 가장 가까운 쪽에 커서를 보인다.
    public func look(atPage page: Int) { doocom_look_at(raw, UInt(max(0, page))) }

    /// 두 번 누른 자리에 머리말·꼬리말·바탕쪽의 글이 있으면 그 안에 커서를 둔다. 없거나 배포용 문서면 거짓이다.
    public func enterRepeated(onPage page: Int, at point: CGPoint) -> Bool { doocom_enter_repeated(raw, UInt(page), point.x, point.y) }

    /// 머리말·꼬리말·바탕쪽에서 본문의 있던 자리로 나온다. 본문에 있었으면 거짓이다.
    @discardableResult
    public func leaveRepeated() -> Bool { doocom_leave_repeated(raw) }

    /// 누른 자리의 그림이나 도형을 고른다. 없으면 거짓이고 아무것도 바뀌지 않는다.
    public func selectObject(onPage page: Int, at point: CGPoint) -> Bool { doocom_select_object_at(raw, UInt(page), point.x, point.y) }

    /// 셀 블록을 잡는다. 이미 잡았으면 표 전체로 넓힌다(F5). 표 안이 아니면 거짓이다.
    @discardableResult
    public func selectBlock() -> Bool { doocom_select_block(raw) }

    /// 셀 블록을 옆 칸으로 옮기거나(`extending`) 늘린다. 셀 블록이 없으면 거짓이다.
    public func moveCells(_ motion: Motion, extending: Bool) -> Bool { doocom_move_cells(raw, motion.raw, extending) }

    /// 표의 앞이나 뒤 칸의 처음으로 커서를 옮긴다(Tab). 표 안이 아니거나 그쪽에 칸이 없으면 거짓이다.
    public func stepCell(forward: Bool) -> Bool { doocom_step_cell(raw, forward) }

    /// `r1c1:r2c3` 꼴의 칸들을 고른다. 적지 않으면 표 전체다.
    public func selectCells(_ cells: String?, of table: String) throws { try check(doocom_select_cells(raw, table, cells)) }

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

    /// 커서가 있는 문단에서 커서의 자리(UTF-16 단위). 고른 것이 있으면 두 끝 가운데 움직이는 쪽이다.
    public var caretOffset: Int { Int(doocom_caret_offset(raw)) }

    /// 커서가 있는 문단 안에서 커서를 옮긴다.
    public func move(toOffset offset: Int, extending: Bool) { doocom_move_in_paragraph(raw, UInt(max(0, offset)), extending) }

    /// 낱말을 찾을 때 쓰는 문단의 글. 자리는 `paragraphText`와 같고, 보이지 않는 것이 낱말을 끊지 않는다.
    public var paragraphWords: String { takeString(doocom_paragraph_words(raw)) ?? "" }

    public var caret: PagePlace { PagePlace(doocom_caret(raw)) }
    /// 고른 글이나 칸이 있는가. 긴 문서를 모두 고르면 네모가 수만 개라, 있는지만 볼 때는 만들지 않는다.
    public var hasSelection: Bool { doocom_has_selection(raw) }
    public var selectionAreas: [PagePlace] { areas(composing: false, on: 0..<pageCount) }
    public var composingAreas: [PagePlace] { areas(composing: true, on: 0..<pageCount) }
    public func selectionAreas(on page: Int) -> [PagePlace] { areas(composing: false, on: page..<page + 1) }
    public func composingAreas(on page: Int) -> [PagePlace] { areas(composing: true, on: page..<page + 1) }

    private func areas(composing: Bool, on pages: Range<Int>) -> [PagePlace] {
        var places = [DoocomPlace](repeating: DoocomPlace(), count: 128)
        func fill() -> Int { Int(doocom_selection_rects(raw, composing, UInt(pages.lowerBound), UInt(pages.count), &places, UInt(places.count))) }
        let count = fill()
        if count > places.count {
            places = [DoocomPlace](repeating: DoocomPlace(), count: count)
            _ = fill()
        }
        return places.prefix(count).map(PagePlace.init)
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

    /// 고치는 중인 머리말·꼬리말·바탕쪽만 제자리에 그린다.
    public func drawRepeated(page: Int, in context: CGContext) {
        doocom_draw_repeated(raw, UInt(page), Unmanaged.passUnretained(context).toOpaque())
    }

    public var state: EngineState? {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try? decoder.decode(EngineState.self, from: Data((takeString(doocom_state(raw)) ?? "").utf8))
    }

    /// 저장하지 않은 것이 있는가. 배치가 실패해 `state`를 모르는 때도 답한다.
    public var isModified: Bool { doocom_is_modified(raw) }

    /// 되돌릴 일이 생길 때마다 달라지는 수
    public var recorded: UInt64 { doocom_recorded(raw) }

    // MARK: 저장

    /// 연 파일이 옮겨졌다. 이후의 `save()`는 거기에 저장한다.
    public func follow(_ url: URL) { doocom_follow(raw, url.path) }

    public enum SaveResult: Equatable {
        case saved
        /// 저장됐지만 그 순간 다른 프로그램도 저장했다. 알려야 할 말이 들어 있다.
        case savedWithConflict(String)
        /// 잃는 것이 있어 저장하지 않았다. 잃는 것이 한 줄에 하나씩 들어 있다. 사용자가 허락하면 `allowingLoss`로 다시 부른다.
        case wouldLose(String)
    }

    /// 연 파일에, 또는 `url`에 저장한다. `url`에 저장하면 이후로는 그 파일을 편집하고, 확장자가 형식을 정한다. 저장되지 않았으면 `.wouldLose`가 아닌 한 던진다. 다른 자리에는 저장할 수 있는 실패는 `SaveBlocked`다.
    public func save(to url: URL? = nil, allowingLoss: Bool = false) throws -> SaveResult {
        var raw: UnsafeMutablePointer<CChar>?
        return try saved(doocom_save(self.raw, url?.path, allowingLoss, &raw), raw)
    }

    /// 글만 텍스트나 Markdown으로 내보낸다. 담지 못하는 것이 있으면 먼저 `.wouldLose`로 말한다.
    public func exportText(to url: URL, markdown: Bool, allowingLoss: Bool = false) throws -> SaveResult {
        var raw: UnsafeMutablePointer<CChar>?
        return try saved(doocom_export_text(self.raw, url.path, markdown, allowingLoss, &raw), raw)
    }

    private func saved(_ result: DoocomSaved, _ raw: UnsafeMutablePointer<CChar>?) throws -> SaveResult {
        let reason = takeString(raw) ?? ""
        switch result {
        case DoocomSaved_Saved: return .saved
        case DoocomSaved_SavedWithConflict: return .savedWithConflict(reason)
        case DoocomSaved_WouldLose: return .wouldLose(reason)
        case DoocomSaved_ChangedOutside: throw SaveBlocked(cause: .changedOutside, reason: reason)
        case DoocomSaved_NotWritable: throw SaveBlocked(cause: .notWritable, reason: reason)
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
    public let author: String
    public let authorEmail: String
    public let authorPage: String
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
