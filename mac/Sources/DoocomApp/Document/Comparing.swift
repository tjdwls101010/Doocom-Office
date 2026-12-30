import AppKit
import DesignSystem
import DoocomKit
import UniformTypeIdentifiers

/// 지금 문서를 지난 때와 견주어 보는 동안의 것. 두컴 AI의 확인할 곳과는 따로다: 확인하는 일이 아니라 보는 일이라, 끝내면 AI의 표시가 그대로 돌아온다.
struct Comparing: Equatable {
    /// 견주는 문서를 부르는 말
    let name: String
    /// 다른 파일이면 그 이름이고, 보기만 한다.
    var file: String?
    var isFile: Bool { file != nil }
    /// 마지막으로 센 것. 모양을 입혀 보는 동안에는 새로 세지 못한다.
    var report: Comparison?
    /// 목록에서 펼친 곳
    var opened: UInt64?
    /// 마지막으로 세고 목록을 다시 그리는 데 걸린 시간
    var cost: TimeInterval = 0
}

extension DocumentWindowController {
    func compare(with past: EngineSession.Past, named name: String) {
        if let trying { return trying.comeForward() }
        finishTyping()
        guard session.compare(with: past) else { return say("해당 시점의 문서가 더 이상 없습니다", isUrgent: true) }
        begin(Comparing(name: name))
    }

    private func begin(_ own: Comparing) {
        stopReading()
        comparing = own
        // 파일을 읽는 동안 본문에 치고 있었으면 초점을 뺏지 않는다. 이어 치는 글이 목록으로 가 사라진다.
        let keepsPage = own.isFile && window?.firstResponder === pageView
        defer { if keepsPage { window?.makeFirstResponder(pageView) } }
        workspace.sidebar.isComparing = true
        readComparison()
        // 파일을 읽는 사이에 다른 탭으로 갔으면, 그 탭의 사이드바를 열거나 말하지 않고 돌아올 때 보인다.
        owesComparison = !(window.map(Tabs.isShown) ?? true)
        if !owesComparison { revealComparison() }
    }

    /// 비교의 목록과 띠를 드러낸다.
    func revealComparison() {
        owesComparison = false
        guard comparing != nil else { return }
        perform("view.history")
        Announcer.say(workspace.compareBar.told, from: pageView)
    }

    /// 비교할 파일을 고르게 한다.
    func chooseComparison() {
        guard let window else { return }
        let panel = NSOpenPanel()
        panel.allowedContentTypes = DocumentController.fileExtensions.compactMap { .init(filenameExtension: $0) }
        (panel.prompt, panel.message) = ("비교", "지금 문서와 비교할 파일을 선택하세요. 선택한 파일은 변경되지 않습니다.")
        panel.beginSheetModal(for: window) { [weak self] answer in
            if answer == .OK, let url = panel.url { self?.compare(withFile: url) }
        }
    }

    /// 큰 파일을 읽는 동안에도 창은 움직인다. 암호 문서면 여는 때와 같은 창으로 묻는다.
    func compare(withFile url: URL, password: String? = nil, ask: @escaping (_ title: String, _ detail: String) -> String? = { HancomDocument.askPassword($0, $1) }) {
        let name = url.lastPathComponent
        stopReading()
        otherFile = url
        say(Self.reading(url))
        Task { [weak self] in
            let read = await Task.detached(priority: .userInitiated) { Result { try OtherFile(opening: url, password: password) } }.value
            // 읽는 동안 다른 파일을 골랐거나 창을 닫았다.
            guard let self, self.otherFile == url else { return }
            if case .success(let file) = read { return self.begin(file, url) }
            self.stopReading()
            switch read {
            case .success: break
            case .failure(is PasswordNeeded):
                let title = password == nil ? "암호가 걸린 문서입니다" : "암호가 올바르지 않습니다"
                if let typed = ask(title, "“\(name)”의 암호를 입력하세요.") { self.compare(withFile: url, password: typed, ask: ask) }
            case .failure(let error): self.say("‘\(name)’을 비교할 수 없습니다: \(error.localizedDescription)", isUrgent: true)
            }
        }
    }

    /// 다 읽었다. 조합하던 글자나 칸에 치던 수가 있으면 끝날 때까지 기다린다. 먼저 넣으면 치던 글자가 끊긴다.
    private func begin(_ file: OtherFile, _ url: URL) {
        guard otherFile == url else { return }
        guard !pageView.hasMarkedText(), NumberField.typing(in: window) == nil else {
            let own = Timer(timeInterval: 0.1, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.begin(file, url) } }
            return RunLoop.main.add(own, forMode: .common)
        }
        stopReading()
        if let trying { return trying.comeForward() }
        session.compare(with: file)
        begin(Comparing(name: "‘\(url.lastPathComponent)’", file: url.lastPathComponent))
    }

    private static func reading(_ url: URL) -> String { "‘\(url.lastPathComponent)’을 읽는 중…" }

    /// 비교할 파일을 다 읽었거나 그만뒀다. 읽는 중이라는 말도 함께 거둔다. 그사이 다른 말을 했으면 그 말은 둔다.
    func stopReading() {
        if let otherFile, workspace.status.message?.text == Self.reading(otherFile) { say(nil) }
        otherFile = nil
    }

    /// 이 창에서 저장한 적이 없으면 연 때의 문서가 저장된 문서다. 되살린 문서만 아니다: 연 때 이미 저장하지 않은 글이 들어 있어, 파일과 견준다.
    func compareWithSaved() {
        let history = session.history
        if let at = history.steps.lazy.compactMap(\.saved).last ?? (session.compare(with: .saved) ? state.saved : nil) { return compare(with: .saved, named: "\(HistoryPane.time(at)) 저장 시점") }
        if let own = document as? HancomDocument, own.isRecovered, let file = own.fileURL { return compare(withFile: file) }
        compare(with: .step(0), named: history.steps.first?.kind == .oldest ? "가장 오래된 시점" : "문서를 연 시점")
    }

    func endComparing() {
        stopReading()
        guard comparing != nil else { return }
        let hadFocus = FocusOrder.holds(workspace.sidebar.compare, in: window) || FocusOrder.holds(workspace.compareBar, in: window)
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readComparison), object: nil)
        session.endComparing()
        comparing = nil
        workspace.sidebar.isComparing = false
        workspace.sidebar.compare.show(nil, opened: nil, against: "", isFile: false)
        workspace.compareBar.show(nil, nil)
        showMarks()
        refreshNow()
        if hadFocus { returnToDocument() }
    }

    /// 비교하는 동안 문서가 바뀌었다. 긴 문서에서는 세는 데 오래 걸려 손이 쉴 때 한다.
    func readComparisonSoon() {
        guard comparing != nil else { return }
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readComparison), object: nil)
        // 짧은 문서라도 바뀐 곳이 수백이면 칠 때마다 늦는다.
        if session.pageCount < 60, comparing?.cost ?? 0 < 0.008 { readComparison() } else { perform(#selector(readComparison), with: nil, afterDelay: 0.3, inModes: [.common]) }
    }

    /// 모양을 입혀 보는 동안에는 셀 수 없다. 앞서 센 것을 두고 끝난 뒤에 센다.
    @objc func readComparison() {
        guard comparing != nil else { return }
        guard trying == nil else { return perform(#selector(readComparison), with: nil, afterDelay: 0.3, inModes: [.common]) }
        let start = ProcessInfo.processInfo.systemUptime
        let report = session.comparison
        comparing?.report = report
        if let opened = comparing?.opened, spots.contains(where: { $0.id == opened }) == false { comparing?.opened = nil }
        showComparison()
        let cost = ProcessInfo.processInfo.systemUptime - start
        comparing?.cost = cost
    }

    private var spots: [ReviewSpot] { comparing?.report?.spots ?? [] }

    private func showComparison() {
        guard let comparing else { return }
        workspace.compareBar.show(comparing.name, comparing.report, opened: comparing.opened)
        workspace.sidebar.compare.show(comparing.report, opened: comparing.opened, against: comparing.file ?? comparing.name, isFile: comparing.isFile)
        showMarks()
    }

    /// 목록의 줄을 펼치고 본문을 그곳으로 옮긴다. 초점은 그대로 둔다.
    func openDifference(_ spot: ReviewSpot) {
        comparing?.opened = spot.id
        showComparison()
        let place = spot.written.first?.first ?? spot.cut.first ?? spot.at
        show(place, place)
    }

    /// 본문의 번호를 눌렀다. 목록의 그 줄을 펼쳐 보인다.
    func revealDifference(_ id: UInt64) {
        guard spots.contains(where: { $0.id == id }) else { return }
        if !state.panels.sidebar || workspace.sidebar.pane != .history { perform("view.history") }
        comparing?.opened = id
        showComparison()
    }

    /// 앞이나 뒤의 바뀐 곳으로 간다. 펼친 곳이 없으면 커서에서 가까운 것부터다.
    func goToDifference(_ way: Int) {
        guard !spots.isEmpty else { return NSSound.beep() }
        let from = spots.firstIndex { $0.id == comparing?.opened }
        let next = from.map { ($0 + way + spots.count) % spots.count } ?? nearest(way)
        openDifference(spots[next])
    }

    private func nearest(_ way: Int) -> Int {
        let page = state.page
        return way > 0 ? spots.firstIndex { ($0.page ?? 0) >= page } ?? 0 : spots.lastIndex { ($0.page ?? 0) <= page } ?? spots.count - 1
    }

    /// 이곳만 그때의 것으로 되돌린다. 본문은 그 자리에 머물고, 목록은 다음 줄을 펼친다.
    func revertDifference(_ spot: ReviewSpot) {
        guard trying == nil, let at = spots.firstIndex(where: { $0.id == spot.id }) else { return NSSound.beep() }
        finishTyping()
        let isDone: Bool
        do { isDone = try session.revertCompared(spot) } catch { return say(error.localizedDescription, isUrgent: true) }
        pageView.refresh(contentChanged: true)
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readComparison), object: nil)
        readComparison()
        // `comparing`을 고치는 중에 그것을 읽는 `spots`를 부르면 앱이 죽는다. 먼저 정해 둔다.
        let next = spots.isEmpty ? nil : spots[min(at, spots.count - 1)].id
        comparing?.opened = next
        showComparison()
        say(isDone ? "변경을 되돌렸습니다. ⌘Z로 취소할 수 있습니다" : "이미 이전 내용과 같습니다")
    }
}
