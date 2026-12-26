import AppKit
import DesignSystem
import DoocomKit

/// 창과 두컴 AI를 잇는다.
extension DocumentWindowController: AssistHost {
    /// 이만큼 치지 않았으면 쉬는 것으로 본다.
    static let rest: TimeInterval = 1

    var documentName: String { (document as? NSDocument)?.fileURL?.lastPathComponent ?? (document as? NSDocument)?.displayName ?? "새 문서" }
    var visiblePages: [Int] { options.allPages ? [workspace.grid.selected + 1] : pageView.visiblePages.map { $0 + 1 } }

    var documentFile: URL? { (document as? NSDocument)?.fileURL }
    var isLocked: Bool { session.summary?.protection == "password" }

    var isResting: Bool {
        ProcessInfo.processInfo.systemUptime - lastTyped >= Self.rest && session.composingLength == 0 && !pageView.hasMarkedText() && NSEvent.pressedMouseButtons == 0 && !isCovered && trying == nil && NumberField.typing(in: window) == nil
    }

    func finishTyping() {
        NumberField.commitTyping(in: window)
        pageView.finishComposing()
    }

    /// 보던 자리와 초점은 그대로 둔다. 되돌리기는 편집 하나로 남는다.
    func assistantChangedDocument() {
        pageView.refresh(scrollToCaret: false, contentChanged: true)
        assistant?.readReview()
    }

    /// 설정에서 켜고 끈 것을 창에 맞춘다.
    func fitAssistant() {
        guard preferences.assistIsOn != (assistant != nil) else { return }
        if preferences.assistIsOn {
            let own = Assistant(preferences: preferences)
            own.host = self
            assistant = own
            let panel = AssistPanel(assistant: own, preferences: preferences)
            let update = own.onChange
            own.onChange = { [weak self] in
                update()
                self?.scheduleRefresh()
            }
            own.onMarks = { [weak self] in self?.showMarks() }
            panel.onGo = { [weak self] in self?.show($0, $1) }
            panel.onReturn = { [weak self] in self?.returnToDocument() }
            panel.onSettings = { NSApplication.shared.actions?.act(.assistSettings) }
            panel.focus = { [weak self] in self?.assistFocus ?? (.none, false) }
            workspace.setAssist(panel)
            workspace.status.onAssist = { [weak self] in self?.showAssistant() }
        } else {
            assistant?.close()
            assistant = nil
            workspace.setAssist(nil)
            closeAssistant()
            showMarks()
        }
        installToolbar()
    }

    func toggleAssistant() {
        if !preferences.assistIsOn { preferences.assistIsOn = true }
        if options.assist, state.panels.assist { return closeAssistant() }
        if AssistCenter.shared.found == nil { AssistCenter.shared.look(programs: preferences.assistPrograms) }
        change { $0.assist = true }
        assistant?.isShown = true
        workspace.layoutSubtreeIfNeeded()
        workspace.assist?.update()
        workspace.assist?.takeFocus()
        refreshNow()
    }

    /// 상태줄에서 두컴 AI를 눌렀다. 판을 열고, 확인할 곳이 있으면 그 첫 곳을 보인다.
    func showAssistant() {
        if !(options.assist && state.panels.assist) { toggleAssistant() }
        guard let assistant, !assistant.isWorking, let first = assistant.report.map(ReviewWords.ordered)?.first else { return }
        workspace.assist?.open(first)
    }

    private func closeAssistant() {
        assistant?.isShown = false
        change { $0.assist = false }
        returnToDocument()
    }

    /// 표시가 바뀌었다.
    func showMarks() {
        pageView.reviewMarks.isOn = assistant?.report != nil
        pageView.reviewMarks.opened = assistant?.opened
        pageView.setNeedsDisplay(pageView.visibleRect)
    }

    /// 카드나 답이 가리킨 곳을 보인다. 초점은 옮기지 않는다. 겹친 판에 가리면 가리지 않게 굴린다.
    private func show(_ from: String, _ to: String) {
        guard trying == nil else { return }
        finishTyping()
        do { try session.select(from: from, to: to) } catch { return say("그곳을 찾지 못했습니다. 그사이 지워졌을 수 있습니다", isUrgent: true) }
        leaveAllPages(restoring: false)
        pageView.refresh()
        guard state.panels.floats, let panel = workspace.assist else { return }
        let hidden = pageView.convert(panel.bounds, from: panel).minX
        let place = pageView.viewRect(session.caret)
        if place.maxX > hidden - 12 { pageView.scroll(CGPoint(x: pageView.visibleRect.minX + place.maxX - hidden + 40, y: pageView.visibleRect.minY)) }
    }

    /// 고른 것과, 채울 칸이 많은 문서인가
    private var assistFocus: (AssistIdea.Focus, hasBlanks: Bool) {
        let context = state.context
        let focus: AssistIdea.Focus = switch context.selected.kind {
        case .text: .text
        case .cells: .table
        case .object: context.object?.kind == "table" ? .table : .none
        case .caret: .none
        }
        // 문서 전체를 보므로 문서가 바뀌었을 때만 다시 묻는다.
        if blanks?.recorded != session.recorded { blanks = (session.recorded, session.hasBlanks) }
        return (focus, blanks?.many ?? false)
    }

    /// 고친 곳이 있을 때 문서가 바뀌었다. 긴 문서에서는 세는 데 오래 걸려 손이 쉴 때 한다.
    func readReviewSoon() {
        guard assistant?.report != nil || assistant?.turns.isEmpty == false else { return }
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readReview), object: nil)
        if session.pageCount < 60 { readReview() } else { perform(#selector(readReview), with: nil, afterDelay: 0.3, inModes: [.common]) }
    }

    @objc private func readReview() { assistant?.readReview() }
}
