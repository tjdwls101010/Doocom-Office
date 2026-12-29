import AppKit
import DesignSystem
import DoocomKit

/// 지금 문서를 지난 때와 견주어 보는 동안의 것. 두컴 AI의 확인할 곳과는 따로다: 확인하는 일이 아니라 보는 일이라, 끝내면 AI의 표시가 그대로 돌아온다.
struct Comparing: Equatable {
    /// 견주는 문서를 부르는 말
    let name: String
    /// 마지막으로 센 것. 모양을 입혀 보는 동안에는 새로 세지 못한다.
    var report: ReviewReport?
    /// 목록에서 펼친 곳
    var opened: UInt64?
    /// 마지막으로 세고 목록을 다시 그리는 데 걸린 시간
    var cost: TimeInterval = 0
}

extension DocumentWindowController {
    func compare(with past: EngineSession.Past, named name: String) {
        if let trying { return trying.comeForward() }
        finishTyping()
        guard session.compare(with: past) else { return say("그때의 문서가 이제 없습니다", isUrgent: true) }
        comparing = Comparing(name: name)
        workspace.sidebar.isComparing = true
        perform("view.history")
        readComparison()
        if comparing != nil { Announcer.say(workspace.compareBar.told, from: pageView) }
    }

    /// 이 창에서 저장한 적이 없으면 연 때의 문서가 저장된 문서다.
    func compareWithSaved() {
        let history = session.history
        if let at = history.steps.lazy.compactMap(\.saved).last ?? (session.compare(with: .saved) ? state.saved : nil) { return compare(with: .saved, named: "\(HistoryPane.time(at)) 저장한 문서") }
        compare(with: .step(0), named: history.steps.first?.kind == .oldest ? "가장 오래된 기록" : "연 때의 문서")
    }

    func endComparing() {
        guard comparing != nil else { return }
        let hadFocus = FocusOrder.holds(workspace.sidebar.compare, in: window) || FocusOrder.holds(workspace.compareBar, in: window)
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readComparison), object: nil)
        session.endComparing()
        comparing = nil
        workspace.sidebar.isComparing = false
        workspace.sidebar.compare.show(nil, opened: nil)
        workspace.compareBar.show(nil, spots: nil)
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
        workspace.compareBar.show(comparing.name, spots: comparing.report?.spots.count)
        workspace.sidebar.compare.show(comparing.report, opened: comparing.opened)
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
        do { try session.revertCompared(spot) } catch { return say(error.localizedDescription, isUrgent: true) }
        pageView.refresh(contentChanged: true)
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readComparison), object: nil)
        readComparison()
        // `comparing`을 고치는 중에 그것을 읽는 `spots`를 부르면 앱이 죽는다. 먼저 정해 둔다.
        let next = spots.isEmpty ? nil : spots[min(at, spots.count - 1)].id
        comparing?.opened = next
        showComparison()
        say("한 곳을 되돌렸습니다. ⌘Z로 다시 살릴 수 있습니다")
    }
}
