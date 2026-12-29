import AppKit
import DesignSystem
import DoocomKit
import UniformTypeIdentifiers

/// 대화가 일하는 문서 창
@MainActor
protocol AssistHost: AnyObject {
    var session: EngineSession { get }
    var documentName: String { get }
    /// 보이는 쪽들. 1부터 센다.
    var visiblePages: [Int] { get }
    /// 저장한 적 없는 문서면 비어 있다.
    var documentFile: URL? { get }
    /// 암호가 걸렸거나 저장하면 걸릴 문서인가
    var isLocked: Bool { get }
    /// 지금 결과를 넣어도 되는가. 치거나 누르는 중이거나 창이 덮여 있으면 아니다.
    var isResting: Bool { get }
    /// 사람이 지금 이 문서를 쓰고 있는가. 다른 탭이나 다른 윈도우가 앞이면 아니다.
    var isInFront: Bool { get }
    /// 작업 기록에서 지난 때를 보고 있어 `isResting`이 아닌가
    var isLookingBack: Bool { get }
    /// 다른 시점이나 파일과 비교하는 중인가
    var isComparing: Bool { get }
    /// 보낼 문서에 치던 글을 마저 넣는다.
    func finishTyping()
    /// 두컴 AI가 문서를 고쳤거나 되돌렸다. 커서와 보던 자리는 그대로 둔다.
    func assistantChangedDocument()
    /// 창의 상태줄에 보일 말
    func say(_ text: String?, isUrgent: Bool)
}

/// 한 번 부탁하고 답을 들은 것
struct AssistTurn: Equatable, Identifiable {
    enum State: Equatable {
        case working
        case done
        case stopped
        case failed(AssistTrouble)
    }

    let id: Int
    var ask: String
    /// 부탁에 붙였던 것들의 이름
    var chips: [String]
    /// AI가 읽은, 폴더의 파일들
    var read: [String] = []
    /// 붙인 파일들. 보낸 뒤에도 눌러 볼 수 있다. 보관하지는 않는다.
    var files: [Assistant.Sent] = []
    /// 이 부탁을 보내며 놓은, 앞에서 붙인 자료들의 이름
    var shed: [String] = []
    /// AI에게 간 부탁의 번호. 답이 말한 곳을 찾을 때 쓴다.
    var number: Int?
    /// 지금 하는 일
    var step: String?
    /// 그 일의 이름. 도구를 쓰는 일에만 있다.
    var stepName: String?
    /// AI가 보낸 추론. 화면에만 있고, 보관하지도 다음 요청에 넣지도 않는다.
    var thought = ""
    /// 다음에 오는 추론은 새 문단이다.
    var startsThought = false
    /// 마친 일들. 같은 일을 이어서 했으면 하나로 센다.
    var done: [Done] = []
    var since = Date.now

    struct Done: Equatable {
        let name: String
        var times = 1
        /// 한 일이 아니라 도구를 부르기 전에 한 말
        var isSaid = false
    }

    /// 하던 일을 마치고 다음 일로 간다.
    mutating func go(to step: String, name: String? = nil) {
        if let stepName {
            if done.last?.name == stepName, done.last?.isSaid == false { done[done.count - 1].times += 1 } else { done.append(Done(name: stepName)) }
        }
        (self.step, self.stepName) = (step, name)
    }
    /// 묻기만 하는 부탁이었는가. 보낸 때의 모드로 굳는다.
    var isAsking = false
    /// 답. 다 답하기 전에는 하는 중인 말이라 옅게 보인다.
    var answer = ""
    /// 마지막 도구를 부르기 전에 한 말. 그 뒤로 말이 없으면 이것이 답이다.
    var aside = ""
    /// 고치기를 부른 뒤에 하고, 또 다른 도구를 부르기 전에 한 말. 그 뒤로 말이 없으면 이것이 답이다.
    var late = ""
    /// 고치는 도구를 부른 적이 있다. 그 뒤의 말("고쳤습니다")은 문서에 들어가기 전에는 사실이 아닐 수 있어 끝날 때까지 보이지 않는다.
    var hasEdited = false
    /// 지금 보일 말이 있는가
    var showsAnswer: Bool { !answer.isEmpty && (state != .working || !hasEdited) }
    /// 다 답했는가. 아니면 하는 중이거나 하다 만 말이다.
    var isFirm: Bool { state == .done }
    /// 엔진이 센 사실 한 줄
    var facts: String?
    /// 답과 문서가 다를 수 있을 때의 사실. AI의 말보다 위에 보인다.
    static let unchanged = "문서는 변경되지 않았습니다"
    /// AI가 읽기만 한 곳을 그사이 사람이 고쳤으면 그 사실 한 줄. 답이 옛 글을 보고 한 말일 수 있다.
    var outdated: ReviewWords.Outdated?
    /// 지난 대화를 이은 자리에 두는 말. 답의 아래에 보인다.
    var joined: String?
    /// 이 답이 고친 곳의 수
    var changed = 0
    var state = State.working
    /// 답이 가리킨 곳을 그때의 쪽 번호로 굳힌 글. 나중에 문서가 달라져도 보관하는 말은 달라지지 않는다.
    var settled: String?
    /// 남기지 않을 말이다. 보관을 꺼 둔 동안이나 암호를 건 뒤에 나눴거나, 남겼다가 지웠다.
    var isPrivate = false
    /// 이미 남겼다. 뒤에 보관을 꺼도 지우지 않는다.
    var isKept = false
    /// 시작할 때까지 보관을 끈 횟수와 모두 지운 횟수. 그 뒤에 또 있었으면 남기지 않는다.
    var era = Era(unkept: 0, cleared: 0)
    struct Era: Equatable { var unkept, cleared: Int }
    /// 사람이 한 부탁이 아니라, 대화를 새로 시작했는데 남아 있는 고친 곳들의 자리다.
    var isLeftover: Bool { ask.isEmpty }
}

/// 문서 창 하나의 대화. 무엇을 보내고 언제 넣는지를 정하고, 화면은 이것을 그리기만 한다.
@MainActor
final class Assistant {
    enum Mode: String, CaseIterable, Sendable {
        case ask, review, auto
        var name: String { switch self { case .ask: "질문"; case .review: "검토"; case .auto: "자동" } }
        var told: String {
            switch self {
            case .ask: "답만 하고 문서는 고치지 않습니다"
            case .review: "바로 고치고, 고친 곳마다 표시를 남깁니다"
            case .auto: "바로 고치고 표시를 남기지 않습니다"
            }
        }
        var icon: String { switch self { case .ask: "bubble.left"; case .review: "eye"; case .auto: "bolt" } }
    }

    /// 부탁이 문서의 어디까지 닿는가. 사람이 조각을 떼면 좁은 것에서 넓은 것으로, 끝에는 문서 없이로 간다.
    enum Sight: Equatable {
        case chosen(paragraphs: [String]), document, nothing
    }

    struct Attached: Equatable, Identifiable {
        let id: Int
        /// AI가 부르는 이름
        let name: String
        /// 사람이 붙인 파일의 이름. 형식을 바꿨으면 `name`과 다르다.
        let original: String
        /// 파일이거나 폴더다.
        var file: AssistAttachment?
        var folder: AssistFolder?
        let url: URL
        var size: Int
        /// 폴더에서 켜 둔 파일의 수
        var count: Int?
        /// 조각에 보이는 이름
        var title: String { count.map { "\(name) · 파일 \($0.formatted())개" } ?? name }
        var sent: Sent { Sent(id: id, name: name, url: url, isFolder: folder != nil) }
        /// 뒤에 붙인 이것이 앞의 `other`를 갈음하는가. 폴더는 이름이 같아도 다른 곳의 것이면 둘이다.
        func replaces(_ other: Attached) -> Bool { (folder != nil) == (other.folder != nil) && (folder != nil ? url == other.url : name == other.name) }
        var isPicture: Bool { folder == nil && UTType(filenameExtension: (name as NSString).pathExtension)?.conforms(to: .image) == true }
        static func == (a: Attached, b: Attached) -> Bool { a.id == b.id && a.count == b.count }
    }

    /// 요청의 조각에 보이는, 붙여 보낸 것. 내용은 쥐지 않는다: 쥐면 빼거나 놓은 자료가 대화가 끝날 때까지 메모리에 남는다.
    struct Sent: Equatable, Identifiable {
        let id: Int
        let name: String
        let url: URL
        var isFolder = false
    }

    /// 조각의 이름이 붙인 파일이 아니라 고른 글의 것인가
    static func isChoice(_ chip: String) -> Bool { chip.wholeMatch(of: /(선택한|고른) 글 \d+문단/) != nil }

    weak var host: AssistHost?
    private let center: AssistCenter
    private let preferences: Preferences
    private var room: AssistRoom?

    private(set) var turns: [AssistTurn] = []
    /// 확인하지 않은 곳들
    private(set) var report: ReviewReport?
    /// 카드에서 펼친 곳
    var opened: UInt64? { didSet { if opened != oldValue { tell() } } }
    /// 다음 부탁에 붙일 것들
    private(set) var attached: [Attached] = []
    /// 이 대화에서 지금까지 붙여 보낸 것들. AI가 아직 부를 수 있다. 엔진의 대화가 쥔 것과 같게 움직인다.
    private(set) var kept: [Attached] = []
    /// 사람이 뺐거나 너무 많아 놓은 것들
    private(set) var dropped: Set<Int> = []
    /// 한 번에 붙일 수 있는 바이트. 대화가 쥐는 한도와 같다.
    static let most = 100 << 20
    /// 이번에 붙인 것만으로 한도를 넘었는가
    var isOverfull: Bool { attached.reduce(0) { $0 + $1.size } > Self.most }
    var mode: Mode { didSet { tell() } }
    /// '고른 글' 조각을 뗐다. 고른 것이 바뀌면 다시 붙는다.
    private var droppedChoice: [String]?
    private var droppedDocument = false
    /// 패널을 닫아 둔 동안 답이 끝났다.
    private(set) var hasNews = false
    /// 패널이 보이는가
    var isShown = false { didSet { if isShown { hasNews = false } } }

    /// 암호 문서를 보내도 된다고 이 창에서 답한 AI들
    private var allowed: Set<String> = []
    /// 암호 문서라 보내기 전에 답을 기다리는 부탁. 붙인 것들은 그대로 두고 답을 들은 뒤에 보낸다.
    private(set) var asking: String?
    /// 보내도 된다고 하면 할 일
    private var allowedNext: (() -> Void)?
    /// 터미널의 프로그램이 이 암호 문서를 읽으려 해서 묻는 중이다.
    private(set) var isTerminalAsking = false
    /// 암호 문서를 터미널에 열어도 된다고 이 창에서 답했다.
    private(set) var isOpenToTerminal = false

    /// 화면을 다시 그릴 때다.
    var onChange: () -> Void = {}
    /// 본문의 표시를 다시 그릴 때다.
    var onMarks: () -> Void = {}

    private var nextID = 0
    /// 보낸 부탁. 다시 하기에 쓴다.
    private var last: (ask: AssistRoom.Ask, text: String, chips: [String], files: [Attached])?
    /// 보관하는 이 대화. 다른 문서의 것이 되면(다른 이름으로 저장) 새 대화로 남긴다.
    private var record: AssistRecord?
    /// 보관했던 대화를 이어 간다. 자리가 생기면 AI에게 알려 준다.
    private var recalled: [AssistRoom.Recalled]?
    /// 넣으면 말할 사실. 넣기 전에 보이면 거짓말이다.
    private var fitted: (facts: String, changed: Int, outdated: ReviewWords.Outdated?)?
    private var waitingSince: Date?
    private enum Putting { case waiting, fitting, fitted }
    /// 답을 마친 뒤 결과를 넣기까지
    private var putting: Putting?
    private var timer: Timer?

    init(center: AssistCenter = .shared, preferences: Preferences) {
        (self.center, self.preferences) = (center, preferences)
        mode = preferences.assistMode
    }

    private func tell() { onChange() }
    static let thinking = "추론하는 중"

    // MARK: 지금 형편

    /// 배포용 문서에서는 고를 것 없이 질문이다.
    var modeNow: Mode { host?.session.state?.editable == false ? .ask : mode }
    /// 사람이 나눈 말이 있는가
    var hasTalk: Bool { turns.contains { !$0.isLeftover } }

    var isWorking: Bool { turns.last?.state == .working }
    var step: String? { isWorking ? turns.last?.step : nil }

    /// 부탁을 받을 AI. 고른 것이 없거나 쓸 수 없게 됐으면 쓸 수 있는 첫 것이다.
    var agent: AssistAgent? { center.ready.first { $0.kind == preferences.assistAgent } ?? center.ready.first }

    var sight: Sight {
        if droppedDocument { return .nothing }
        let chosen = host?.session.chosenParagraphs ?? []
        return chosen.isEmpty || chosen == droppedChoice ? .document : .chosen(paragraphs: chosen)
    }

    /// 조각을 하나 뗀다. '고른 글'을 떼면 '이 문서'가 되고, 그것까지 떼면 문서를 보지 않는 대화다.
    func dropSight() {
        switch sight {
        case .chosen(let own): droppedChoice = own
        case .document: droppedDocument = true
        case .nothing: return
        }
        tell()
    }

    /// 문서를 다시 붙인다.
    func seeDocument() {
        (droppedDocument, droppedChoice) = (false, nil)
        tell()
    }

    // MARK: 자료

    /// 읽고 있는 파일의 이름들. 다 읽기 전에 보내면 자료 없이 간다.
    private(set) var reading: [String] = []

    func startReading(_ names: [String]) {
        reading += names
        tell()
    }

    func finishReading(_ name: String) {
        if let at = reading.firstIndex(of: name) { reading.remove(at: at) }
        tell()
    }

    /// 붙여 넣은 그림의 이름. 번호는 줄지 않아, 하나를 떼고 또 붙여도 남은 것과 겹치지 않는다.
    func namePasted() -> String {
        pasted += 1
        return "붙여넣은 이미지 #\(pasted)"
    }
    private var pasted = 0
    /// 새 대화를 시작할 때마다 는다. 앞의 대화에서 읽던 폴더가 늦게 와도 새 대화에 붙지 않는다.
    private(set) var talk = 0

    /// 이 대화에서 이미 쓰는 이름과, 그것이 원래 어느 파일이었는가
    var names: [AttachmentReader.Named] { (kept + attached).map { .init(name: $0.name, original: $0.original) } }

    /// `url`은 크게 볼 때 열 파일, `original`은 사람이 붙인 파일의 이름이다. 같은 파일을 또 붙이면 뒤의 것이 앞의 것을 대신한다.
    func attach(_ file: AssistAttachment, from url: URL, original: String, size: Int? = nil) {
        nextID += 1
        attached.removeAll { $0.folder == nil && $0.original == original }
        attached.append(Attached(id: nextID, name: file.name, original: original, file: file, url: url, size: size ?? file.size))
        tell()
    }

    /// 폴더를 붙이고, 뒤에서 글을 읽기 시작한다. 목록만 되면 보낼 수 있다. 같은 폴더를 또 붙이면 새 목록이 앞의 것을 대신한다.
    func attach(_ folder: AssistFolder, from url: URL) {
        nextID += 1
        for own in attached where own.folder != nil && own.url == url { own.folder?.close() }
        attached.removeAll { $0.folder != nil && $0.url == url }
        let base = url.lastPathComponent
        // 다른 곳의 이름이 같은 폴더면 어디 있는 것인지 덧붙인다.
        let isTaken = (kept + attached).contains { $0.name == base && $0.url != url }
        let name = isTaken ? "\(base) (\(url.deletingLastPathComponent().lastPathComponent))" : base
        attached.append(Attached(id: nextID, name: name, original: name, folder: folder, url: url, size: 0, count: Self.count(folder)))
        Task { [weak self] in
            await Task.detached(priority: .utility) { folder.prepare() }.value
            self?.countFiles()
        }
        tell()
    }

    private static func count(_ folder: AssistFolder) -> Int { folder.listing.files.count { $0.isOn && $0.trouble == nil } }

    /// 파일을 끄거나 켰거나, 읽지 못한 것이 드러났다.
    func countFiles() {
        for at in attached.indices { attached[at].count = attached[at].folder.map(Self.count) }
        for at in kept.indices { kept[at].count = kept[at].folder.map(Self.count) }
        tell()
    }

    func detach(_ id: Int) {
        for own in attached where own.id == id {
            AttachmentReader.forget(own.url)
            own.folder?.close()
            // 보내지 못해 칸으로 돌아온 것을 떼었다. '다시 하기'가 도로 보내지 않는다.
            forgetLast(own)
        }
        attached.removeAll { $0.id == id }
        tell()
    }

    /// 앞에서 붙여 보낸 자료를 이 대화에서 뺀다. '다시 하기'와 다른 AI로 바꾼 뒤의 요청에도 가지 않는다. 이미 보낸 것은 거둘 수 없다.
    func drop(_ id: Int) {
        guard !isWorking, let own = kept.first(where: { $0.id == id }) else { return }
        if let file = own.file { room?.detach(file) }
        if let folder = own.folder { room?.detach(folder) }
        AttachmentReader.forget(own.url)
        kept.removeAll { $0.id == id }
        dropped.insert(id)
        forgetLast(own)
        tell()
    }

    /// 뗀 것을 마지막 요청에서도 뺀다.
    private func forgetLast(_ own: Attached) {
        last?.ask.attachments.removeAll { $0 === own.file }
        last?.ask.folders.removeAll { $0 === own.folder }
        last?.files.removeAll { $0.id == own.id }
        last?.chips.removeAll { $0 == own.name }
    }

    // MARK: 부탁

    /// 받아 두었으면 참이다. 보내지 못한 까닭은 대화에 보인다.
    @discardableResult
    func send(_ text: String) -> Bool {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !isWorking, reading.isEmpty, !isOverfull, let host, let agent, let found = center.found else { return false }
        guard mayTell(agent, sees: sight != .nothing) else {
            hold(text) { [weak self] in self?.send(text) }
            return true
        }
        asking = nil
        host.finishTyping()
        var ask = AssistRoom.Ask(agent: agent, path: found.path, mode: modeNow.rawValue, text: text, name: host.documentName)
        let chosen = center.choices(agent, preferences).sent
        (ask.model, ask.effort) = (chosen.model, chosen.effort)
        ask.visible = host.visiblePages
        (ask.attachments, ask.folders) = (attached.compactMap(\.file), attached.compactMap(\.folder))
        var chips = attached.map(\.name)
        switch sight {
        case .nothing: ask.sees = false
        case .document: break
        case .chosen(let own):
            ask.inside = own
            chips.insert("선택한 글 \(own.count)문단", at: 0)
        }
        return begin(ask, text, chips, attached)
    }

    /// 암호 문서의 글을 이 AI에게 보내도 된다고 했는가. 문서를 떼어도 앞에서 나눈 말에 그 글이 들어 있을 수 있다.
    private func mayTell(_ agent: AssistAgent, sees: Bool) -> Bool { host?.isLocked != true || allowed.contains(agent.kind) || !sees && !hasTalk }

    private func hold(_ text: String, _ next: @escaping () -> Void) {
        (asking, allowedNext, isTerminalAsking) = (text, next, false)
        tell()
    }

    func askForTerminal() {
        guard asking == nil else { return }
        isTerminalAsking = true
        tell()
    }

    /// 암호 문서의 물음에 답했다.
    func answerLock(_ isAllowed: Bool) {
        if isTerminalAsking {
            (isTerminalAsking, isOpenToTerminal) = (false, isAllowed)
            return tell()
        }
        guard asking != nil, let agent else { return }
        let next = allowedNext
        (asking, allowedNext) = (nil, nil)
        if isAllowed {
            allowed.insert(agent.kind)
            next?()
        }
        tell()
    }

    private func begin(_ ask: AssistRoom.Ask, _ text: String, _ chips: [String], _ files: [Attached], shed: [String] = []) -> Bool {
        guard let host else { return false }
        nextID += 1
        attached.removeAll(where: files.contains)
        turns.append(AssistTurn(id: nextID, ask: text, chips: chips, files: files.map(\.sent), shed: shed, step: "시작하는 중", isAsking: ask.mode == Mode.ask.rawValue, isPrivate: !preferences.assistKeeps, era: era))
        last = (ask, text, chips, files)
        do {
            let room = try room ?? center.open { [weak self] in self?.hear($0) }
            self.room = room
            if let recalled { room.startOver(with: recalled) }
            recalled = nil
            let sent = try room.ask(ask, about: host.session)
            turns[turns.count - 1].number = sent.number
            kept.removeAll { own in files.contains { $0.replaces(own) } }
            kept += files
            let old = kept.filter { $0.folder == nil && sent.shed.contains($0.name) }
            dropped.formUnion(old.map(\.id))
            kept.removeAll(where: old.contains)
            turns[turns.count - 1].shed += sent.shed
        } catch {
            // 엔진이 받지 않았다. 다시 하지 않고 새로 적어 보내도 붙인 것이 함께 가게 돌려놓는다.
            attached = files + attached
            finish(.failed(AssistTrouble(error.localizedDescription, .again)))
        }
        tell()
        return true
    }

    /// 막혔던 마지막 부탁을 그대로 다시 보낸다. 고른 AI가 바뀌었으면 그 AI에게 보낸다. 문서는 지금 것을 본다.
    func again() {
        guard !isWorking, var own = last, let host, let found = center.found else { return }
        // 로그인이 풀렸다고 했던 AI도 사람이 다시 로그인했을 수 있다. 진짜 답은 보내 봐야 안다.
        let same = center.agent(own.ask.agent.kind).flatMap { $0.program == nil ? nil : $0 }
        let chosen = preferences.assistAgent.flatMap(center.agent).flatMap { $0.program == nil ? nil : $0 }
        guard let agent = chosen ?? same ?? agent else { return }
        guard mayTell(agent, sees: own.ask.sees) else { return hold(own.text) { [weak self] in self?.again() } }
        (own.ask.agent, own.ask.path) = (agent, found.path)
        let sent = center.choices(agent, preferences).sent
        (own.ask.model, own.ask.effort) = (sent.model, sent.effort)
        // 고른 글만 고치기로 한 부탁이다. 그 문단들이 지금 어디인지 따라가고, 하나라도 없어졌으면 넓히지 않고 다시 고르게 한다.
        if let inside = own.ask.inside, let number = turns.last?.number {
            let now = inside.compactMap { room?.place($0, toldIn: number, in: host.session)?.at }
            guard now.count == inside.count else {
                if !turns.isEmpty { turns[turns.count - 1].state = .failed(AssistTrouble("선택했던 글이 변경되었습니다. 글을 다시 선택한 후 요청하세요.", nil)) }
                return tell()
            }
            own.ask.inside = now
        }
        // 이미 남긴 것은, 남기지 않을 다시 하기가 대신할 수 없다.
        var shed: [String] = []
        if case .failed = turns.last?.state, turns.last?.isKept != true || preferences.assistKeeps { shed = turns.removeLast().shed }
        _ = begin(own.ask, own.text, own.chips, own.files, shed: shed)
    }

    func stop() {
        guard isWorking else { return }
        room?.stop()
        // 이미 답을 마치고 넣기를 기다리는 중이어도 넣지 않는다.
        settleTimer()
    }

    /// 나눈 말을 지우고 새로 시작한다. 문서와 확인하지 않은 표시는 그대로다.
    func startOver() {
        settleTimer()
        room?.startOver()
        forgetSent()
        talk += 1
        (turns, last, opened, asking, allowedNext, record, recalled) = ([], nil, nil, nil, nil, nil, nil)
        (kept, dropped) = ([], [])
        hasLeft = false
        leaveOver()
        tell()
    }

    /// 붙여 보낸 것 가운데 임시 폴더에 둔 것을 지운다. 보내기 전의 것은 칸에 남아 있다.
    private func forgetSent() {
        for own in turns.flatMap(\.files) where !attached.contains(where: { $0.id == own.id }) { AttachmentReader.forget(own.url) }
    }

    /// 확인하지 않은 곳이 대화보다 오래 남아 있으면 그것을 볼 자리를 만든다. 다 확인하면 사라진다.
    private func leaveOver() {
        guard report != nil else { return turns.removeAll(where: \.isLeftover) }
        guard !turns.contains(where: \.isLeftover), !turns.contains(where: { $0.state != .working }) else { return }
        nextID += 1
        turns.insert(AssistTurn(id: nextID, ask: "", chips: [], answer: "앞에서 고친 곳이 아직 남아 있습니다.", state: .done), at: 0)
    }

    // MARK: 보관

    /// 이 문서의 지난 대화들. 지금 하는 것은 뺀다.
    var past: [AssistRecord] { host?.documentFile.map { file in center.records.of(file).filter { $0.id != record?.id } } ?? [] }

    /// 나눈 말을 남긴다. 저장한 적 없는 문서면 처음 저장할 때 남는다.
    func keep() {
        for at in turns.indices {
            let own = turns[at]
            // 묻는 도중에 껐다 켰어도, 저장한 적 없는 문서에서 모두 지웠어도 그 앞의 말은 남기지 않는다.
            let isUnkept = !own.isKept && (!preferences.assistKeeps || own.era.unkept != era.unkept)
            if host?.isLocked == true || isUnkept || own.era.cleared != era.cleared { turns[at].isPrivate = true }
        }
        guard preferences.assistKeeps, let host, !host.isLocked, let file = host.documentFile.map(AssistRecords.path) else { return }
        if let own = record {
            // 앱 안에서 이름을 바꿨으면 보관한 것이 먼저 따라가 있다.
            record = center.records[own.id]
            // 설정에서 지웠다. 그때까지 나눈 말을 다음 답과 함께 되살리지 않는다.
            if record == nil { for at in turns.indices where turns[at].isKept { turns[at].isPrivate = true } }
        }
        let keeping = turns.indices.filter { turns[$0].state != .working && !turns[$0].isLeftover && !turns[$0].isPrivate }
        let own = keeping.map { at in
            let turn = turns[at]
            let trouble: String? = switch turn.state { case .failed(let own): own.told; case .stopped: AssistTrouble.stopped.told; default: nil }
            return AssistRecord.Turn(ask: turn.ask, chips: turn.chips, read: turn.read.isEmpty ? nil : turn.read, answer: turn.settled ?? turn.answer, facts: turn.facts, outdated: turn.outdated?.settled, changed: turn.changed, trouble: trouble)
        }
        guard !own.isEmpty, own != record?.turns || record?.file != file else { return }
        let now = AssistRecord(id: record?.file == file ? record?.id ?? UUID() : UUID(), file: file, changed: .now, turns: own)
        do {
            try center.records.put(now)
            record = now
            for at in keeping { turns[at].isKept = true }
        } catch { host.say("지난 대화를 저장할 수 없습니다: \(error.localizedDescription)", isUrgent: false) }
    }

    private var era: AssistTurn.Era { .init(unkept: preferences.timesUnkept, cleared: center.records.timesCleared) }

    /// 지난 대화를 이어 간다. 지금 하던 것은 이미 남아 있다.
    func resume(_ own: AssistRecord) {
        startOver()
        turns = own.turns.map { turn in
            nextID += 1
            return AssistTurn(id: nextID, ask: turn.ask, chips: turn.chips, read: turn.read ?? [], answer: turn.answer, facts: turn.told, outdated: turn.outdated.map { .init(said: "", told: $0, settled: $0) }, changed: turn.changed, state: turn.trouble.map { .failed(AssistTrouble($0, nil)) } ?? .done, isKept: true, era: era)
        }
        if turns.count > Self.recalls { turns[turns.count - 1].joined = "AI에게는 이 위의 최근 \(Self.recalls)번만 전합니다. 그보다 앞의 말은 화면에만 있습니다." }
        record = own
        // 글을 고른 것은 자료가 아니다.
        recalled = own.turns.map { .init(ask: $0.ask, answer: $0.recalled, attached: $0.chips.filter { !Self.isChoice($0) }) }
        tell()
    }

    /// 이 대화를 보관한 것까지 지운다.
    func erase() {
        let id = record?.id
        startOver()
        if let id, !center.records.remove([id]) { host?.say("보관한 대화를 삭제할 수 없습니다. 지난 대화에 남아 있습니다", isUrgent: true) }
        tell()
    }

    /// '새 대화'를 눌러 비웠다. 방금 떠난 대화로 돌아가라고 권하지 않는다.
    private(set) var hasLeft = false
    func startFresh() {
        startOver()
        hasLeft = true
        tell()
    }

    /// 보관하지 못해 화면에만 있는 말이 있는가. 다른 대화로 옮기면 사라진다.
    var hasUnkept: Bool {
        // 남겼던 것을 설정이나 다른 창에서 지웠으면 이제 화면에만 있다.
        let isGone = record.map { center.records[$0.id] == nil } ?? true
        return turns.contains { !$0.isLeftover && $0.state != .working && (!$0.isKept || isGone) }
    }
    /// 지금 하는 것 말고 보관한 대화가 있는가
    var hasOthers: Bool { center.records.count > (record.flatMap { center.records[$0.id] } == nil ? 0 : 1) }
    /// 지금 하는 대화가 이것인가
    func isOn(_ own: AssistRecord) -> Bool { record?.id == own.id && hasTalk }
    /// 지금 하는 것을 뺀, 보관한 대화 모두
    var others: [AssistRecord] { center.records.everything.filter { $0.id != record?.id } }
    /// 비어 있는 대화에서 이어 가자고 할, 이 문서의 가장 새 대화
    var recent: AssistRecord? { hasTalk || hasLeft ? nil : past.first }
    /// 엔진이 다음 AI에게 전하는 지난 문답의 수(`prompt.rs`의 `KEPT`)
    static let recalls = 10

    /// 창이 닫힌다.
    func close(waits: Bool = false) {
        settleTimer()
        room?.close(waits: waits)
        room = nil
        // 읽던 폴더가 닫은 뒤에 와서 붙지 않는다. 붙으면 창도 없이 끝까지 뽑는다.
        talk += 1
        forgetSent()
        for own in attached { AttachmentReader.forget(own.url) }
        for own in attached + kept { own.folder?.close() }
        (kept, attached, last) = ([], [], nil)
    }

    // MARK: 오는 말

    func hear(_ event: AssistEvent) {
        // 앞의 부탁에 대한 늦은 말은 버린다.
        func isCurrent(_ number: Int) -> Bool { isWorking && turns.last?.number == number }
        let at = turns.count - 1
        switch event {
        case .step(let number, let told, let name) where isCurrent(number): turns[at].go(to: told, name: name)
        case .aside(let number) where isCurrent(number):
            // 도구를 부르기 전에 한 말은 하던 일의 이야기다("확인하고 있습니다"). 끝난 답에 남으면 아직 하는 중으로 읽힌다. 읽던 말이 사라지지 않게 마친 일들에 한 줄로 둔다. 고치기를 부른 뒤의 말은 보인 적이 없다.
            guard !turns[at].answer.isEmpty else { break }
            if turns[at].hasEdited { turns[at].late = turns[at].answer } else {
                turns[at].aside = turns[at].answer
                turns[at].done.append(.init(name: Prose.plain(turns[at].answer) { [turn = turns[at]] in place($0, in: turn)?.page }, isSaid: true))
            }
            turns[at].answer = ""
        case .editing(let number) where isCurrent(number): (turns[at].hasEdited, turns[at].answer, turns[at].late) = (true, "", "")
        case .thought(let number, let text) where isCurrent(number):
            if turns[at].startsThought, !turns[at].thought.isEmpty { turns[at].thought += "\n\n" }
            turns[at].startsThought = false
            turns[at].thought += text
        case .thinking(let number) where isCurrent(number):
            turns[at].startsThought = true
            guard turns[at].step != Self.thinking else { return }
            turns[at].go(to: Self.thinking)
        case .read(let number, let files) where isCurrent(number): turns[at].read = files
        case .message(let number) where isCurrent(number):
            if !turns[at].answer.isEmpty { turns[at].answer += "\n\n" }
        case .text(let number, let text) where isCurrent(number): turns[at].answer += text
        case .finished(let number, let hasChanges, let hasEdited) where isCurrent(number):
            if hasChanges { wait(.waiting) } else {
                // 고치려다 못 했거나, 고칠 수 있는데 부르지도 않았으면 AI가 고쳤다고 할 수 있다. 문서는 그대로라고 먼저 말한다.
                turns[at].facts = hasEdited || !turns[at].isAsking ? AssistTurn.unchanged : nil
                countOutdated(in: number)
                finish(.done)
            }
        case .fitted(let number, let report, let outdated, let before, let after) where isCurrent(number) && putting == .fitting:
            fitted = (ReviewWords.facts(report, pages: (before, after)), report?.spots.count ?? 0, outdated.flatMap(ReviewWords.outdated))
            putting = .fitted
            put()
        case .clashed(let number, let place) where isCurrent(number):
            // 고쳤다는 답을 남겨 두면 문서와 다른 말이 된다.
            (turns[at].answer, turns[at].aside) = ("", "")
            finish(.failed(AssistTrouble("요청한 후 편집한 부분이라 결과를 넣지 않았습니다. 지금 문서로 다시 요청할 수 있습니다.", place.map { .goTo($0) } ?? .again)))
        case .stopped(let number) where isCurrent(number): finish(.stopped)
        case .failed(let number, let reason, let until, let said) where isCurrent(number):
            guard let agent = last?.ask.agent else { return }
            finish(.failed(.failed(reason, agent, until: until, said: said)))
            if reason == .signedOut { center.look(for: preferences) }
        default: return
        }
        tell()
    }

    private func finish(_ state: AssistTurn.State) {
        settleTimer()
        guard !turns.isEmpty else { return }
        turns[turns.count - 1].state = state
        let own = turns[turns.count - 1]
        switch state {
        // 고치려다 못 했으면, 고치기 전의 말을 답으로 되살리지 않는다.
        case .done: if own.answer.isEmpty { turns[turns.count - 1].answer = own.hasEdited ? own.late : own.aside }
        // 하다 만 말도 고치기를 부르기 전의 것만 남긴다. 넣지 못한 결과를 말하는 것일 수 있다.
        case .stopped, .failed: if own.hasEdited || own.answer.isEmpty { turns[turns.count - 1].answer = own.aside }
        case .working: break
        }
        let turn = turns[turns.count - 1]
        turns[turns.count - 1].settled = Prose.settled(turn.answer) { place($0, in: turn)?.page }
        (turns[turns.count - 1].step, turns[turns.count - 1].stepName, turns[turns.count - 1].done) = (nil, nil, [])
        if !isShown { hasNews = true }
        // 답이 카드를 이어 받는다.
        turns.removeAll(where: \.isLeftover)
        keep()
        // 다른 문서를 쓰고 있으면, 그 문서의 일로 들리지 않게 어느 문서인지만 말한다.
        let isInFront = host?.isInFront ?? true
        Announcer.say(isInFront ? Self.spoken(turns.last) : "“\(host?.documentName ?? "")”에서 두컴 AI가 답을 마쳤습니다", from: NSApplication.shared.keyWindow?.contentView ?? NSView())
        tell()
    }

    /// 고치지 않은 답은 끝나자마자 센다. 조합 중인 글자는 아직 문서의 것이 아니라서, 확정될 때까지 기다린다.
    private func countOutdated(in number: Int) {
        guard let host, let at = turns.firstIndex(where: { $0.number == number }) else { return }
        guard host.session.composingLength == 0 else {
            let own = Timer(timeInterval: 0.3, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.countOutdated(in: number) } }
            return RunLoop.main.add(own, forMode: .common)
        }
        guard let own = room?.outdated(in: number, host.session).flatMap(ReviewWords.outdated) else { return }
        turns[at].outdated = own
        // 기다리는 동안 답은 이미 끝났다. 보관한 것에도 적는다.
        if turns[at].state != .working { keep(); tell() }
    }

    // MARK: 넣기

    private func settleTimer() {
        timer?.invalidate()
        (timer, putting, fitted, waitingSince) = (nil, nil, nil, nil)
    }

    private func wait(_ next: Putting) {
        putting = next
        turns[turns.count - 1].go(to: "문서에 넣는 중")
        put()
    }

    /// 사람이 쉬는 때에 넣는다. 그사이 문서가 바뀌었으면 다시 맞춘다.
    private func put() {
        timer?.invalidate()
        guard let putting, let host, let room else { return }
        guard host.isResting else {
            // 창을 열어 두었거나 칸에 값을 치던 중이면 오래 기다릴 수 있다. 왜 멈춰 있는지 말한다.
            if let waitingSince, Date.now.timeIntervalSince(waitingSince) > 3 {
                turns[turns.count - 1].step = host.isComparing ? "비교를 끝내면 문서에 넣습니다" : host.isLookingBack ? "기록에서 돌아오거나 이어서 고치면 문서에 넣습니다" : "진행 중인 작업을 마치면 문서에 넣습니다"
                tell()
            }
            waitingSince = waitingSince ?? .now
            return later()
        }
        // 한글은 마지막 글자가 늘 조합 중이다. 손을 뗐으면 확정하고 넣는다.
        host.finishTyping()
        switch putting {
        case .waiting:
            self.putting = .fitting
            room.fit(to: host.session)
        case .fitting: return
        case .fitted:
            switch room.take(into: host.session) {
            case .busy: later()
            case .stale:
                self.putting = .fitting
                room.fit(to: host.session)
            case .nothing:
                (turns[turns.count - 1].answer, turns[turns.count - 1].aside) = ("", "")
                finish(.failed(AssistTrouble("결과를 문서에 넣을 수 없습니다. 문서는 변경되지 않았습니다.", .again)))
            case .taken:
                if let fitted { (turns[turns.count - 1].facts, turns[turns.count - 1].changed, turns[turns.count - 1].outdated) = fitted }
                host.assistantChangedDocument()
                finish(.done)
            }
        }
    }

    private func later() {
        let own = Timer(timeInterval: 0.2, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.put() } }
        RunLoop.main.add(own, forMode: .common)
        timer = own
    }

/// 끝났을 때 화면을 읽어 주는 사람에게 할 말
    static func spoken(_ turn: AssistTurn?) -> String? {
        guard let turn else { return nil }
        return switch turn.state {
        case .working: nil
        case .stopped: "요청을 중단했습니다. 문서는 변경되지 않았습니다"
        case .failed(let own): own.told
        case .done: [turn.changed > 0 ? "두컴 AI가 \(turn.changed)곳을 고쳤습니다. \(turn.facts ?? "")" : turn.facts, turn.changed > 0 || turn.answer.isEmpty && turn.facts != nil ? nil : "두컴 AI가 답했습니다", turn.outdated?.said].compactMap { $0 }.joined(separator: ". ")
        }
    }

    // MARK: 고친 곳

    /// 문서가 바뀌었을 수 있다. 표시는 되돌리기와 함께 사라지고 돌아온다. 두컴 AI를 껐다 켰거나 대화를 새로 시작했어도 남은 것은 남아 있다.
    func readReview() {
        let now = host?.session.review
        if now != report {
            report = now
            if let opened, now?.spots.contains(where: { $0.id == opened }) != true { self.opened = nil }
            leaveOver()
            tell()
        }
        // 고친 곳이 그대로여도 앞의 글이 밀려 자리가 달라졌을 수 있다.
        onMarks()
    }

    /// 이 곳들을 확인했다. `nil`이면 모두다.
    func accept(_ spots: [ReviewSpot]?) {
        host?.session.accept(spots)
        readReview()
    }

    func revert(_ spots: [ReviewSpot]?) {
        guard let host else { return }
        host.finishTyping()
        do {
            let left = try host.session.revert(spots)
            if left > 0 { host.say("이후에 편집한 \(left)곳은 그대로 두었습니다", isUrgent: false) }
        } catch { host.say(error.localizedDescription, isUrgent: true) }
        host.assistantChangedDocument()
    }

    /// 답이 말한 곳. 옮겨 갔으면 옮겨 간 곳이고, 없어졌으면 `nil`이다.
    func place(_ address: String, in turn: AssistTurn) -> (at: String, page: Int?)? {
        guard let host, let number = turn.number else { return nil }
        return room?.place(address, toldIn: number, in: host.session)
    }
}
