import CDoocom
import Foundation

/// 이 Mac에 있는 AI의 도구 하나
public struct AssistAgent: Decodable, Equatable, Sendable, Identifiable {
    public enum Status: String, Decodable, Sendable { case signedIn = "signed_in", signedOut = "signed_out", unknown }

    /// 실행 파일의 이름: `claude`, `codex`, `agy`
    public let kind: String
    /// 찾은 실행 파일. 없으면 깔려 있지 않다.
    public let program: String?
    public let status: Status
    /// 요금제의 이름을 아는 도구면 그것
    public let plan: String?
    /// 터미널에서 로그인하는 명령
    public let login: String
    /// 따로 고르지 않았을 때의 모델과 노력 수준
    public let model: String?
    public let effort: String?
    public var id: String { kind }

    public init(kind: String, program: String?, status: Status, plan: String? = nil, login: String = "", model: String? = nil, effort: String? = nil) {
        (self.kind, self.program, self.status, self.plan, self.login, self.model, self.effort) = (kind, program, status, plan, login, model, effort)
    }
}

/// AI의 도구가 알려 준 모델 하나
public struct AssistModel: Codable, Equatable, Sendable {
    /// 고르면 도구에 주는 이름. `opus`처럼 그 계열의 가장 새 모델을 가리키는 별칭이기도 하다.
    public let id: String
    /// 도구가 알려 준 정식 이름
    public let name: String
    /// 고를 수 있는 노력 수준. 낮은 것부터다. 비어 있으면 받지 않는다.
    public let efforts: [Effort]
    /// 따로 고르지 않았을 때 답하는 모델
    public var isUsual: Bool
    public let isOlder: Bool
    /// 골라 두었는데 새 목록에서 사라졌다. 도구가 아니라 앱이 적는다.
    public var isGone = false

    public struct Effort: Codable, Equatable, Sendable {
        public let level: String
        /// 노력 수준을 모델의 이름에 넣은 도구에서, 이 수준의 모델을 부르는 이름
        public let model: String?
        public init(_ level: String, model: String? = nil) { (self.level, self.model) = (level, model) }
    }

    public init(id: String, name: String, efforts: [Effort] = [], isUsual: Bool = false, isOlder: Bool = false, isGone: Bool = false) {
        (self.id, self.name, self.efforts, self.isUsual, self.isOlder, self.isGone) = (id, name, efforts, isUsual, isOlder, isGone)
    }

    /// 도구에 묻는다. 몇 초 걸리기도 한다. 묻지 못했으면 비어 있다. `folder`는 `AssistDesk`에 준 곳이다.
    public static func all(of agent: AssistAgent, path: String, folder: URL) async -> [AssistModel] {
        guard let program = agent.program else { return [] }
        return await withCheckedContinuation { done in
            DispatchQueue.global(qos: .utility).async {
                let own = JSONValue(parsing: takeString(doocom_ai_models(agent.kind, program, path, folder.path)) ?? "").array ?? []
                done.resume(returning: own.compactMap { one in
                    guard let id = one["id"]?.string, let name = one["name"]?.string else { return nil }
                    return AssistModel(id: id, name: name, efforts: (one["efforts"]?.array ?? []).compactMap { own in own["level"]?.string.map { Effort($0, model: own["model"]?.string) } }, isUsual: one["is_usual"]?.bool ?? false, isOlder: one["is_older"]?.bool ?? false)
                })
            }
        }
    }
}

/// 찾은 도구들과, 그것을 찾은 로그인 셸의 `PATH`
public struct AssistAgents: Decodable, Equatable, Sendable {
    public let path: String
    public let agents: [AssistAgent]
    public init(path: String = "", agents: [AssistAgent] = []) { (self.path, self.agents) = (path, agents) }

    /// 로그인 셸과 도구마다 묻는다. 몇 초 걸리기도 한다. `programs`는 사람이 직접 고른 실행 파일들이다.
    public static func find(programs: [String: String]) async -> AssistAgents {
        let given = JSONValue.object(programs.mapValues { .string($0) }).text
        return await withCheckedContinuation { done in
            DispatchQueue.global(qos: .userInitiated).async {
                done.resume(returning: JSONValue(parsing: takeString(doocom_ai_find(given)) ?? "").decoded(AssistAgents.self) ?? AssistAgents())
            }
        }
    }
}

/// AI가 고친 곳들. 이름과 뜻은 엔진의 `ReviewReport`에 있다.
public struct ReviewReport: Decodable, Equatable, Sendable {
    public let spots: [ReviewSpot]
    public let figures: [Figure]
    public let looksKept: Bool
    /// 템플릿을 채웠거나 새로 만든 문서면, 아직 채우지 않은 곳들과 그 첫 곳의 쪽
    public var unfilled: Unfilled?
    public var unfilledPage: Int?

    public struct Figure: Decodable, Equatable, Sendable {
        public let at: String
        public let before: String
        public let after: String?
    }
}

/// AI가 읽은 뒤에 사람이 글을 고친 곳들. `count`에는 지워서 갈 수 없는 곳도 든다.
public struct Outdated: Decodable, Equatable, Sendable {
    public let count: Int
    public let spots: [Spot]

    public struct Spot: Decodable, Equatable, Sendable {
        /// 답이 말하는 주소와 같은 문서의 것. `AssistRoom.place`로 푼다.
        public let at: String
        public let page: Int?
    }
}

public struct ReviewSpot: Decodable, Equatable, Sendable, Identifiable {
    public enum Kind: String, Decodable, Sendable { case text, look, added, removed, rebuilt, moved, setting, filled, begun }

    public let ids: [UInt64]
    public let number: Int
    public let kind: Kind
    public let at: String
    public let page: Int?
    /// 표의 칸이면 앞 칸이나 머리 칸의 글
    public let label: String?
    public let before: String?
    public let after: String?
    /// 무엇이 무엇으로 바뀌었는지, 앞에서부터. 많거나 길면 앞의 것만이고 모두의 수는 `changeCount`다. 글이 바뀌지 않은 곳(모양, 옮김, 나누고 이은 것)과 묶어 보이는 곳(템플릿, 새 문서)이면 비었다.
    public var changes: [TextChange] = []
    public var changeCount = 0
    /// 새로 놓은 것과 없앤 것의 갈래(`table`, `picture`…)
    public var addedObjects: [String] = []
    public var goneObjects: [String] = []
    /// 새로 쓴 글의 구간들. 저마다 [처음, 끝]이다.
    public let written: [[String]]
    public let cut: [String]
    public let paragraphs: [String]
    public let count: Int
    public let look: Look?
    public let setting: String?
    public let canRevert: Bool
    /// 템플릿을 채운 것이면 곳마다. 많으면 앞의 것만이고 모두의 수는 `count`다.
    public var parts: [Part] = []
    public var id: UInt64 { ids.first ?? 0 }

    public struct Part: Decodable, Equatable, Sendable {
        public let at: String
        public let page: Int?
        /// 지금 글. 문단을 없앴으면 `nil`이다.
        public let text: String?

        public init(at: String, page: Int?, text: String?) { (self.at, self.page, self.text) = (at, page, text) }
    }

    public struct Look: Decodable, Equatable, Sendable {
        public let char: JSONValue
        public let para: JSONValue
        public let style: String?
        public let mixed: Bool
        public let object: [String]
        public let body: Int
        public let inside: Int
        public let othersBody: Int
        public let othersInside: Int
        /// 앞의 값
        public var was = Before(char: .null, para: .null, style: nil)

        /// `Look`에 든 것마다 앞의 값. 여럿이었으면 이름이 없다.
        public struct Before: Decodable, Equatable, Sendable {
            public let char: JSONValue
            public let para: JSONValue
            public let style: String?
        }
    }
}

/// 바뀐 글 한 토막. 낱말과 수의 전체다.
public struct TextChange: Decodable, Equatable, Sendable {
    /// 옛 글. 더하기만 했으면 비었다.
    public let before: String
    /// 지금 글. 지우기만 했으면 비었다.
    public let after: String
    /// 바로 앞과 뒤의 바뀌지 않은 글
    public let head, tail: String
    public let at: String
    /// 길어서 뒤를 잘랐다.
    public let isCut: Bool

    public init(before: String, after: String, head: String = "", tail: String = "", at: String = "s1/p1", isCut: Bool = false) { (self.before, self.after, self.head, self.tail, self.at, self.isCut) = (before, after, head, tail, at, isCut) }
}

/// 견주고 있는 때나 파일과 달라진 곳들
public struct Comparison: Decodable, Equatable, Sendable {
    public let report: ReviewReport
    /// 파일끼리 견주며 뺀, 눈에 보이지 않는 차이의 수
    public let skipped: Int
    /// 두 문서에 같은 글이 거의 없다.
    public let isUnrelated: Bool
    public var spots: [ReviewSpot] { report.spots }

    private enum Keys: String, CodingKey { case skipped, isUnrelated }
    public init(from decoder: Decoder) throws {
        report = try ReviewReport(from: decoder)
        let own = try decoder.container(keyedBy: Keys.self)
        (skipped, isUnrelated) = (try own.decode(Int.self, forKey: .skipped), try own.decode(Bool.self, forKey: .isUnrelated))
    }
}

/// 부탁하는 동안 오는 것. 뜻은 `doocom_assist::Event`에 있다.
public enum AssistEvent: Equatable, Sendable {
    public enum Reason: String, Sendable { case missing, signedOut = "signed_out", limit, model, lost, outside, silent, broken }

    case step(Int, String, name: String)
    /// 도구의 답을 받고 생각하는 중이다.
    case thinking(Int)
    /// AI가 보낸 추론의 한 조각. 앞에 `thinking`이 왔으면 새 문단이다.
    case thought(Int, String)
    case message(Int)
    /// 지금까지 이 요청에서 AI가 읽은, 폴더의 파일들
    case read(Int, files: [String])
    /// 여기까지의 말은 도구를 부르기 전에 한, 하던 일의 이야기다.
    case aside(Int)
    case text(Int, String)
    /// 고치는 도구를 불렀다. 말과 같은 차례로 온다.
    case editing(Int)
    /// `hasEdited`인데 고친 것이 없으면, 거절됐거나 달라진 것이 없다.
    case finished(Int, hasChanges: Bool, hasEdited: Bool)
    case fitted(Int, ReviewReport?, Outdated?, before: Int, after: Int)
    case clashed(Int, at: String?)
    case stopped(Int)
    case failed(Int, Reason, until: Date?, said: String)

    init?(_ own: JSONValue) {
        let number = Int(own["number"]?.number ?? 0)
        let text = { (name: String) in own[name]?.string ?? "" }
        switch own["kind"]?.string {
        case "step": self = .step(number, text("told"), name: text("name"))
        case "thinking": self = .thinking(number)
        case "thought": self = .thought(number, text("text"))
        case "message": self = .message(number)
        case "read": self = .read(number, files: (own["files"]?.array ?? []).compactMap(\.string))
        case "text": self = .text(number, text("text"))
        case "aside": self = .aside(number)
        case "editing": self = .editing(number)
        case "finished": self = .finished(number, hasChanges: own["has_changes"]?.bool ?? false, hasEdited: own["has_edited"]?.bool ?? false)
        case "fitted": self = .fitted(number, own["report"]?.decoded(ReviewReport.self), own["outdated"]?.decoded(Outdated.self), before: Int(own["pages"]?.array?.first?.number ?? 0), after: Int(own["pages"]?.array?.last?.number ?? 0))
        case "clashed": self = .clashed(number, at: own["at"]?.string)
        case "stopped": self = .stopped(number)
        case "failed": self = .failed(number, Reason(rawValue: text("reason")) ?? .broken, until: own["until"]?.number.map { Date(timeIntervalSince1970: $0) }, said: text("said"))
        default: return nil
        }
    }
}

/// 앱에 하나 있는 두컴 AI의 자리
public final class AssistDesk: @unchecked Sendable {
    let raw: OpaquePointer

    /// `folder`는 앱의 자료 폴더 안에서 쓸 곳, `helper`는 `doocom` 실행 파일이다.
    public init(folder: URL, helper: URL) throws {
        var error: UnsafeMutablePointer<CChar>?
        guard let raw = doocom_desk_open(folder.path, helper.path, &error) else { throw EngineError(reason: takeString(error) ?? "두컴 AI를 준비할 수 없다") }
        self.raw = raw
    }

    deinit { doocom_desk_free(raw) }
}

/// 터미널의 `doocom … --open`에 여는 문
@MainActor
public final class AssistDoor {
    public enum Wants: String, Sendable { case list, read, edit, put, over }

    public struct Knock: Sendable {
        public let id: UInt64
        public let wants: Wants
        /// 문서의 이름이나 경로. 없으면 하나뿐인 창이다.
        public let name: String?

        init?(_ own: JSONValue) {
            guard let id = own["id"]?.number, let wants = own["wants"]?.string.flatMap(Wants.init) else { return nil }
            (self.id, self.wants, name) = (UInt64(id), wants, own["name"]?.string)
        }
    }

    private var raw: OpaquePointer?
    /// 해 보기를 마친 것들
    private var tried: Set<UInt64> = []

    /// `hear`는 주 스레드에서, 온 차례대로 불린다.
    public init(folder: URL, hear: @escaping @MainActor @Sendable (Knock) -> Void) throws {
        let ear = DoorEar()
        raw = doocom_door_open(folder.path, listenAtDoor, Unmanaged.passRetained(ear).toOpaque())
        guard raw != nil else { throw EngineError(reason: "터미널에서 열린 문서를 사용할 수 없다") }
        ear.hear = { [weak self] in
            if $0.wants == .put { self?.tried.insert($0.id) }
            if $0.wants == .over { self?.tried.remove($0.id) }
            hear($0)
        }
    }

    isolated deinit { doocom_door_free(raw) }

    public func list(_ id: UInt64, _ documents: [JSONValue]) { if let raw { doocom_door_list(raw, id, JSONValue.array(documents).text) } }

    /// `isWrong`이면 부른 말이 틀린 것이고, 아니면 지금 할 수 없는 일이다.
    public func refuse(_ id: UInt64, isWrong: Bool = false, _ told: String) {
        tried.remove(id)
        if let raw { doocom_door_refuse(raw, id, isWrong, told) }
    }

    /// 지금 문서를 암호를 풀어 내준다. 읽어도 되는 문서에만 부른다.
    public func give(_ id: UInt64, window: String, name: String, _ session: EngineSession) { if let raw { doocom_door_give(raw, id, window, name, session.raw) } }

    /// 부른 쪽이 보던 문서에서 명령들을 해 본다. 되면 `put`이 온다.
    public func edit(_ id: UInt64, window: String) { if let raw { doocom_door_edit(raw, id, window) } }

    public func isTried(_ id: UInt64) -> Bool { tried.contains(id) }

    /// 해 본 고침을 넣고 부른 쪽에 답한다. 거짓이면 조금 뒤에 다시 부른다.
    public func put(_ id: UInt64, into session: EngineSession) -> Bool {
        guard let raw else { return true }
        let isDone = doocom_door_put(raw, id, session.raw)
        if isDone { tried.remove(id) }
        return isDone
    }
}

@MainActor
private final class DoorEar {
    var hear: (AssistDoor.Knock) -> Void = { _ in }
}

private let listenAtDoor: DoocomTold = { text, user in
    guard let text, let user, let knock = AssistDoor.Knock(JSONValue(parsing: String(cString: text))) else { return }
    let ear = Unmanaged<DoorEar>.fromOpaque(user).takeUnretainedValue()
    CFRunLoopPerformBlock(CFRunLoopGetMain(), CFRunLoopMode.commonModes.rawValue) { MainActor.assumeIsolated { ear.hear(knock) } }
    CFRunLoopWakeUp(CFRunLoopGetMain())
}

/// 부탁에 붙인 자료. 여러 부탁에 함께 쓸 수 있다.
public final class AssistAttachment: @unchecked Sendable {
    let raw: OpaquePointer
    /// AI가 부르는 이름. 줄바꿈처럼 이름에 둘 수 없는 글자는 빈칸이 된다.
    public let name: String
    /// 엔진이 쥐고 있는 바이트. PDF는 뽑은 글의 크기다.
    public let size: Int

    /// 긴 문서는 여는 데 오래 걸릴 수 있어 주 스레드에서 부르지 않는다. `text`를 주면 파일 대신 그 글을 붙인다.
    public init(opening url: URL, text: String? = nil) throws {
        var error: UnsafeMutablePointer<CChar>?
        guard let raw = doocom_attachment_open(url.path, text, &error) else { throw EngineError(reason: takeString(error) ?? "파일을 읽을 수 없다") }
        self.raw = raw
        let told = JSONValue(parsing: takeString(doocom_attachment_told(raw)) ?? "")
        (name, size) = (told["name"]?.string ?? url.lastPathComponent, Int(told["size"]?.number ?? 0))
    }

    deinit { doocom_attachment_free(raw) }
}

/// 붙인 폴더의 목록
public struct FolderListing: Equatable, Sendable {
    public struct File: Equatable, Sendable, Identifiable {
        public enum Kind: String, Sendable { case document, pdf, picture, text }
        /// AI가 이 파일을 부르는 말
        public let id: String
        /// 폴더 안에서의 경로
        public let path: String
        public let kind: Kind
        public let size: Int
        public var isOn: Bool
        /// 읽지 못했으면 그 까닭. AI의 목록에는 들지 않는다.
        public let trouble: String?
    }

    public enum Reason: String, Sendable { case unknown, large, link, package, notHere = "not_here", unreadable, deep, locked }

    public let name: String
    public var files: [File]
    /// 들지 않은 것들
    public let leftOut: [(why: Reason, count: Int)]
    /// 파일이 많아 앞의 것만 들었다.
    public let isCut: Bool
    /// 아직 글을 읽지 않은 파일의 수
    public let waiting: Int

    public static func == (a: FolderListing, b: FolderListing) -> Bool {
        a.name == b.name && a.files == b.files && a.isCut == b.isCut && a.waiting == b.waiting && a.leftOut.elementsEqual(b.leftOut) { $0 == $1 }
    }

    init(_ own: JSONValue) {
        name = own["name"]?.string ?? ""
        files = (own["files"]?.array ?? []).compactMap { one in
            guard let id = one["id"]?.string, let path = one["path"]?.string, let kind = one["kind"]?.string.flatMap(File.Kind.init) else { return nil }
            return File(id: id, path: path, kind: kind, size: Int(one["size"]?.number ?? 0), isOn: one["is_on"]?.bool ?? true, trouble: one["trouble"]?.string)
        }
        leftOut = (own["left_out"]?.array ?? []).compactMap { one in
            guard let own = one.array, own.count == 2, let why = own[0].string.flatMap(Reason.init), let count = own[1].number else { return nil }
            return (why, Int(count))
        }
        (isCut, waiting) = (own["is_cut"]?.bool ?? false, Int(own["waiting"]?.number ?? 0))
    }
}

/// 두컴 AI에 붙인 폴더. 읽기만 한다. AI에게는 켜 둔 파일의 이름만 먼저 가고, 내용은 AI가 부른 파일만 간다.
public final class AssistFolder: @unchecked Sendable {
    /// 엔진이 모르는 형식을 바꾸는 일: PDF의 글과, AI가 받는 형식의 그림. 앱이 켜질 때 한 번 정한다. 다른 스레드에서 불린다.
    public nonisolated(unsafe) static var readPDF: @Sendable (Data) -> String? = { _ in nil }
    public nonisolated(unsafe) static var portable: @Sendable (Data) -> Data? = { _ in nil }

    let raw: OpaquePointer

    /// 목록만 만든다. 파일이 많으면 오래 걸릴 수 있어 주 스레드에서 부르지 않는다.
    public init(opening url: URL) throws {
        var error: UnsafeMutablePointer<CChar>?
        guard let raw = doocom_folder_open(url.path, folderText, folderPicture, &error) else { throw EngineError(reason: takeString(error) ?? "폴더를 읽을 수 없다") }
        self.raw = raw
    }

    deinit { doocom_folder_free(raw) }

    /// 파일들의 글을 읽어 메모리에 둔다. 다 하거나 `close`할 때까지 돌아오지 않으므로 뒤에서 부른다.
    public func prepare() { doocom_folder_prepare(raw) }
    /// 뗐다. 읽던 일을 멈춘다.
    public func close() { doocom_folder_close(raw) }
    public var listing: FolderListing { FolderListing(JSONValue(parsing: takeString(doocom_folder_listed(raw)) ?? "")) }
    /// 다음 요청부터 이 파일을 보이거나 감춘다.
    public func turn(_ file: Int, on isOn: Bool) { doocom_folder_turn(raw, UInt(file), isOn) }
}

private let folderText: DoocomPdfText = { bytes, count in
    guard let bytes, let text = AssistFolder.readPDF(Data(bytes: bytes, count: Int(count))) else { return nil }
    return strdup(text.replacingOccurrences(of: "\0", with: ""))
}

private let folderPicture: DoocomPicture = { bytes, count, made in
    guard let bytes, let own = AssistFolder.portable(Data(bytes: bytes, count: Int(count))), !own.isEmpty, let room = malloc(own.count) else { return nil }
    own.copyBytes(to: room.assumingMemoryBound(to: UInt8.self), count: own.count)
    made?.pointee = UInt(own.count)
    return room.assumingMemoryBound(to: UInt8.self)
}

/// 사건을 받는 귀. 대화가 닫힌 뒤에 늦은 사건이 와도 살아 있어야 해서 돌려주지 않는다.
private final class Ear: Sendable {
    let hear: @MainActor @Sendable (AssistEvent) -> Void
    init(_ hear: @escaping @MainActor @Sendable (AssistEvent) -> Void) { self.hear = hear }
}

/// 다른 스레드에서 불린다. 주 스레드에 매인 것의 안에 두면 부르는 순간 앱이 죽는다.
private let listen: DoocomTold = { text, user in
    guard let text, let user, let event = AssistEvent(JSONValue(parsing: String(cString: text))) else { return }
    let ear = Unmanaged<Ear>.fromOpaque(user).takeUnretainedValue()
    // 주 스레드가 다른 일의 안에서 실행 고리를 돌리는 동안(메뉴를 펼쳤을 때, 끄는 동안)에도 온 차례대로 닿는다.
    CFRunLoopPerformBlock(CFRunLoopGetMain(), CFRunLoopMode.commonModes.rawValue) { MainActor.assumeIsolated { ear.hear(event) } }
    CFRunLoopWakeUp(CFRunLoopGetMain())
}

/// 문서 창 하나의 대화
@MainActor
public final class AssistRoom {
    public enum Taken { case taken, busy, stale, nothing }

    public struct Ask: Sendable {
        public var agent: AssistAgent
        public var path: String
        public var model: String?
        public var effort: String?
        /// `ask`, `review`, `auto`
        public var mode: String
        public var text: String
        public var name: String
        public var sees = true
        /// 고칠 수 있는 문단들. 없으면 문서 전체다.
        public var inside: [String]?
        public var visible: [Int] = []
        public var attachments: [AssistAttachment] = []
        public var folders: [AssistFolder] = []

        public init(agent: AssistAgent, path: String, mode: String, text: String, name: String) {
            (self.agent, self.path, self.mode, self.text, self.name) = (agent, path, mode, text, name)
            (model, effort) = (agent.model, agent.effort)
        }
    }

    private var raw: OpaquePointer?

    /// `hear`는 주 스레드에서, 온 차례대로 불린다.
    public init(_ desk: AssistDesk, hear: @escaping @MainActor @Sendable (AssistEvent) -> Void) throws {
        let ear = Unmanaged.passRetained(Ear(hear)).toOpaque()
        raw = doocom_room_new(desk.raw, listen, ear)
        if raw == nil { throw EngineError(reason: "두컴 AI의 대화를 열 수 없다") }
    }

    isolated deinit { close() }

    /// `waits`면 AI의 프로세스가 끝날 때까지 기다린다. 앱이 꺼질 때 쓴다.
    public func close(waits: Bool = false) {
        doocom_room_free(raw, waits)
        raw = nil
    }

    /// 부탁의 번호와, 붙인 자료가 모두 합쳐 한도를 넘어 놓은 앞의 것들의 이름
    public func ask(_ ask: Ask, about session: EngineSession) throws -> (number: Int, shed: [String]) {
        guard let raw else { throw EngineError(reason: "닫힌 대화다") }
        let given: JSONValue = [
            "kind": .string(ask.agent.kind), "program": .string(ask.agent.program ?? ""), "path": .string(ask.path),
            "model": ask.model.map(JSONValue.string) ?? .null, "effort": ask.effort.map(JSONValue.string) ?? .null,
            "mode": .string(ask.mode), "text": .string(ask.text), "name": .string(ask.name), "sees": .bool(ask.sees),
            "inside": ask.inside.map { .array($0.map(JSONValue.string)) } ?? .null, "visible": .array(ask.visible.map { .number(Double($0)) }),
        ]
        let files: [OpaquePointer?] = ask.attachments.map(\.raw)
        let folders: [OpaquePointer?] = ask.folders.map(\.raw)
        let answer = withExtendedLifetime((ask.attachments, ask.folders)) { JSONValue(parsing: takeString(doocom_room_ask(raw, session.raw, given.text, files, UInt(files.count), folders, UInt(folders.count))) ?? "") }
        guard let number = answer["number"]?.number else { throw EngineError(reason: answer["error"]?.string ?? "요청을 보낼 수 없다") }
        return (Int(number), (answer["shed"]?.array ?? []).compactMap(\.string))
    }

    public func stop() { if let raw { doocom_room_stop(raw) } }

    /// 지금 문서에 넣을 결과를 만들게 한다. 되면 `fitted`가 온다.
    public func fit(to session: EngineSession) { if let raw { doocom_room_fit(raw, session.raw) } }

    public func take(into session: EngineSession) -> Taken {
        guard let raw else { return .nothing }
        return switch doocom_room_take(raw, session.raw) {
        case DoocomTaken_Taken: .taken
        case DoocomTaken_Busy: .busy
        case DoocomTaken_Stale: .stale
        default: .nothing
        }
    }

    /// 붙인 자료 하나를 이 대화에서 뺀다. 이미 보낸 것은 거둘 수 없다. 답하는 중이거나 이름이 같은 다른 자료가 갈음했으면 거짓이다.
    @discardableResult
    public func detach(_ file: AssistAttachment) -> Bool { raw.map { doocom_room_detach($0, file.raw) } ?? false }

    @discardableResult
    public func detach(_ folder: AssistFolder) -> Bool { raw.map { doocom_room_detach_folder($0, folder.raw) } ?? false }

    /// 보관해 둔 문답 하나. `attached`는 붙였던 자료의 이름들이고, 자료는 이제 없다.
    public struct Recalled: Equatable, Sendable {
        public var ask, answer: String
        public var attached: [String]
        public init(ask: String, answer: String, attached: [String] = []) { (self.ask, self.answer, self.attached) = (ask, answer, attached) }
    }

    /// 새 대화를 시작한다. 붙인 자료도 버린다. `history`를 주면 그 대화를 이어 간다.
    public func startOver(with history: [Recalled] = []) {
        guard let raw else { return }
        doocom_room_start_over(raw, JSONValue.array(history.map { ["ask": .string($0.ask), "answer": .string($0.answer), "attached": .array($0.attached.map(JSONValue.string))] }).text)
    }

    /// 답이 말한 주소가 지금 문서의 어디이고 몇 쪽인가. 없어졌으면 `nil`이다.
    public func place(_ address: String, toldIn number: Int, in session: EngineSession) -> (at: String, page: Int?)? {
        guard let raw else { return nil }
        let own = JSONValue(parsing: takeString(doocom_room_place(raw, session.raw, UInt64(number), address)) ?? "")
        return own["at"]?.string.map { ($0, own["page"]?.number.map { Int($0) }) }
    }

    /// 고친 것 없이 끝난 부탁에서 AI가 읽은 뒤에 사람이 고친 곳들. 끝나자마자 묻는다.
    public func outdated(in number: Int, _ session: EngineSession) -> Outdated? {
        guard let raw else { return nil }
        return JSONValue(parsing: takeString(doocom_room_outdated(raw, session.raw, UInt64(number))) ?? "").decoded(Outdated.self)
    }
}

/// 종이 위에 표시할 고친 곳 하나. 보이는 쪽에 있는 만큼만이다.
public struct ReviewMark: Equatable, Sendable {
    public let id: UInt64
    public let number: Int
    public let kind: ReviewSpot.Kind?
    /// 새로 쓴 글, 글이 빠진 자리(너비가 없다), 모양만 바뀐 문단의 줄
    public let written, cut, lines: [PagePlace]
    /// 새로 쓴 글이 든 낱말의 전체
    public let words: [PagePlace]
    /// 처음 고친 자리가 있는 줄 전체. 번호를 그 왼쪽의 여백에 둔다.
    public let line: PagePlace?
    /// 표의 칸처럼 왼쪽에 여백이 없는 데 있는가, 문단의 처음부터 새로 썼는가
    public let isInCell, startsParagraph: Bool
    /// 바뀐 글이 놓인 줄들
    public let rows: [Row]
    /// 문단이 통째로 빠진 자리들
    public let gone: [Gap]
    /// `rows`와 `gone`이 가리키는 토막들. 보고서는 앞의 것만 적으므로 보이는 것은 여기에 있다.
    public let changes: [Int: TextChange]

    /// 줄 하나의 전체 폭. 칸 안이면 그 칸의 줄이다.
    public struct Row: Equatable, Sendable {
        public let place: PagePlace
        /// 표의 칸이나 글상자나 각주에 있다. 왼쪽이 여백이 아니다.
        public let isInside: Bool
        /// 새로 쓴 글이 있다. 아니면 글이 빠지기만 했다.
        public let isWritten: Bool
        public let changes: [Int]
    }

    /// 남아 있는 이웃 문단의 줄과, 그 위인가 아래인가
    public struct Gap: Equatable, Sendable {
        public let place: PagePlace
        public let isInside: Bool
        public let isAbove: Bool
        public let changes: [Int]
    }
}

extension EngineSession {
    /// 이 쪽들(0부터)에 보이는 고친 곳들
    public func reviewMarks(onPages pages: ClosedRange<Int>) -> [ReviewMark] { marks("review_marks", pages) }
    /// 견주고 있는 때와 달라진 곳들의 자리
    public func comparisonMarks(onPages pages: ClosedRange<Int>) -> [ReviewMark] { marks("comparison_marks", pages) }

    private func marks(_ query: String, _ pages: ClosedRange<Int>) -> [ReviewMark] {
        let own = JSONValue(parsing: takeString(doocom_query(raw, query, JSONValue.object(["pages": .array([.number(Double(pages.lowerBound)), .number(Double(pages.upperBound))])]).text)) ?? "")
        let places = { (all: JSONValue?) -> [PagePlace] in
            (all?.array ?? []).compactMap { one in
                let own = (one.array ?? []).compactMap(\.number)
                return own.count == 5 ? PagePlace(page: Int(own[0]), rect: CGRect(x: own[1], y: own[2], width: own[3], height: own[4])) : nil
            }
        }
        let place = { (one: JSONValue?) in places(one.map { .array([$0]) }).first }
        let numbers = { (one: JSONValue) in (one["changes"]?.array ?? []).compactMap { $0.number.map { Int($0) } } }
        let rows = { (one: JSONValue) in (one["rows"]?.array ?? []).compactMap { row in place(row["at"]).map { ReviewMark.Row(place: $0, isInside: row["inside"]?.bool ?? false, isWritten: row["written"]?.bool ?? false, changes: numbers(row)) } } }
        let gone = { (one: JSONValue) in (one["gone"]?.array ?? []).compactMap { gap in place(gap["at"]).map { ReviewMark.Gap(place: $0, isInside: gap["inside"]?.bool ?? false, isAbove: gap["above"]?.bool ?? true, changes: numbers(gap)) } } }
        let changes = { (one: JSONValue) in
            let all = (one["changes"]?.array ?? []).compactMap { own in own["index"]?.number.flatMap { index in own["change"]?.decoded(TextChange.self).map { (Int(index), $0) } } }
            return Dictionary(all) { first, _ in first }
        }
        return (own.array ?? []).map { ReviewMark(id: UInt64($0["id"]?.number ?? 0), number: Int($0["number"]?.number ?? 0), kind: $0["kind"]?.string.flatMap(ReviewSpot.Kind.init), written: places($0["written"]), cut: places($0["cut"]), lines: places($0["lines"]), words: places($0["words"]), line: place($0["line"]), isInCell: $0["inside"]?.bool ?? false, startsParagraph: $0["starts"]?.bool ?? false, rows: rows($0), gone: gone($0), changes: changes($0)) }
    }

    /// 이 곳들을 확인했다. `nil`이면 모두다. 문서는 바뀌지 않는다.
    public func accept(_ spots: [ReviewSpot]?) { _ = settle(false, spots) }

    /// 이 곳들을 앞의 것으로 되돌린다. `nil`이면 모두다. 되돌리기 한 번이고, 사람이 그 뒤에 고쳐 그대로 둔 수를 준다.
    @discardableResult
    public func revert(_ spots: [ReviewSpot]?) throws -> Int {
        let answer = settle(true, spots)
        if let reason = answer["error"]?.string { throw EngineError(reason: reason) }
        return Int(answer["left"]?.number ?? 0)
    }

    private func settle(_ reverts: Bool, _ spots: [ReviewSpot]?) -> JSONValue {
        let ids = spots.map { JSONValue.array($0.flatMap(\.ids).map { .number(Double($0)) }).text }
        return JSONValue(parsing: takeString(doocom_settle_review(raw, reverts, ids)) ?? "")
    }
}
