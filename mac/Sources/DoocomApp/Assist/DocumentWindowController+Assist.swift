import AppKit
import DesignSystem
import DoocomKit

/// 창과 두컴 AI를 잇는다.
extension DocumentWindowController: AssistHost {
    /// 이만큼 치지 않았으면 쉬는 것으로 본다. 글자를 조합하는 중이면 더 기다린다.
    static let rest: TimeInterval = 1
    static let composingRest: TimeInterval = 2

    var documentName: String { (document as? NSDocument)?.fileURL?.lastPathComponent ?? (document as? NSDocument)?.displayName ?? "새 문서" }
    var visiblePages: [Int] { options.allPages ? [workspace.grid.selected + 1] : pageView.visiblePages.map { $0 + 1 } }

    var documentFile: URL? { (document as? NSDocument)?.fileURL }
    /// 걸려 있거나 걸 예정이거나, 풀기로 했지만 아직 저장하지 않은 것까지다. 디스크의 파일은 아직 잠겨 있다.
    var isLocked: Bool { (session.state?.lock ?? .none) != .none }

    var isResting: Bool {
        let isComposing = session.composingLength > 0 || pageView.hasMarkedText()
        let idle = ProcessInfo.processInfo.systemUptime - lastTyped
        // 앱 전체를 막는 물음(저장하면 잃는 것)이 떠 있을 때 넣으면, 물을 때 없던 것까지 저장된다.
        return idle >= (isComposing ? Self.composingRest : Self.rest) && NSEvent.pressedMouseButtons == 0 && !isCovered && NSApplication.shared.modalWindow == nil && trying == nil && NumberField.typing(in: window) == nil && !isLookingBack
    }

    var isInFront: Bool {
        guard let window, Tabs.isShown(window) else { return false }
        return (NSApplication.shared.mainWindow as? DocumentWindow).map { $0 === window } ?? true
    }

    func finishTyping() {
        NumberField.commitTyping(in: window)
        pageView.finishComposing()
    }

    /// 보던 자리와 초점은 그대로 둔다. 되돌리기는 편집 하나로 남는다.
    func assistantChangedDocument() {
        peeker.keeping {
            pageView.refresh(scrollToCaret: false, contentChanged: true)
            assistant?.readReview()
        }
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
            panel.onRenew = { [weak self] in self?.renewChanges() }
            panel.onReturn = { [weak self] in self?.returnToDocument() }
            panel.onSettings = { NSApplication.shared.actions?.act(.assistSettings) }
            panel.onElsewhere = { [weak self] in self?.openTalk($0, in: $1) }
            panel.focus = { [weak self] in self?.assistFocus ?? (.none, .written) }
            workspace.setAssist(panel)
            // 꺼 두었던 동안에도 확인하지 않은 곳은 남아 있다.
            own.readReview()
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
        if AssistCenter.shared.found == nil { AssistCenter.shared.look(for: preferences) }
        change { ($0.assist, $0.latest, $0.favored) = (true, .assist, nil) }
        workspace.layoutSubtreeIfNeeded()
        workspace.assist?.update()
        workspace.assist?.takeFocus()
        refreshNow()
    }

    /// 템플릿으로 막 연 창이다. 두컴 AI를 쓰는 사람은 메모를 건네는 일이 먼저라 그 입력칸에서, 아니면 첫 채울 자리에서 시작한다.
    func startFilling() {
        session.goToFirstUnfilled(selecting: !preferences.assistIsOn)
        pageView.ignoresHeldReturn = true
        pageView.refresh()
        refreshNow()
        guard preferences.assistIsOn else { return }
        if options.assist, state.panels.assist { workspace.assist?.takeFocus() } else { toggleAssistant() }
    }

    /// 상태줄에서 두컴 AI를 눌렀다. 판을 열고, 확인할 곳이 있으면 그 첫 곳을 보인다.
    func showAssistant() {
        if !(options.assist && state.panels.assist) { toggleAssistant() }
        guard let assistant, !assistant.isWorking, let first = assistant.report.map(ReviewWords.ordered)?.first else { return }
        workspace.assist?.open(first)
    }

    /// 다른 문서의 지난 대화를 그 문서에서 이어 간다. 이미 열려 있으면 그 창으로 간다. 이 창의 대화는 그대로다.
    private func openTalk(_ record: AssistRecord, in file: URL) {
        NSDocumentController.shared.openDocument(withContentsOf: file, display: true) { [weak self] document, _, error in
            guard let own = document?.windowControllers.lazy.compactMap({ $0 as? DocumentWindowController }).first else {
                if let error, (error as NSError).code != NSUserCancelledError { self?.say("문서를 열 수 없습니다: \(error.localizedDescription)", isUrgent: true) }
                return
            }
            own.continueTalk(record)
        }
    }

    func continueTalk(_ record: AssistRecord) {
        if !(options.assist && state.panels.assist) { toggleAssistant() }
        // 그 창에서 하고 있는 바로 그 대화면 가기만 한다. 다시 이으면 붙인 자료와 그사이 나눈 말을 잃는다.
        guard assistant?.isOn(record) != true else { return workspace.assist?.takeFocus() ?? () }
        // 앱 밖에서 암호를 건 문서면 여는 순간에 지웠다.
        guard AssistCenter.shared.records[record.id] != nil else { return say(isLocked ? "문서에 암호가 설정되어 지난 대화를 삭제했습니다" : "해당 대화는 이미 삭제되었습니다", isUrgent: true) }
        guard let panel = workspace.assist, !panel.resume(record), assistant?.isWorking == true else { return }
        say("답이 끝난 후 지난 대화를 열 수 있습니다", isUrgent: true)
    }

    /// 터미널의 프로그램이 암호 문서를 읽으려 한다. 판을 열어 묻되 초점은 그대로 둔다.
    func askForTerminal() {
        assistant?.askForTerminal()
        guard !(options.assist && state.panels.assist) else { return }
        change { ($0.assist, $0.latest, $0.favored) = (true, .assist, nil) }
        refreshNow()
    }

    private func closeAssistant() {
        // 옆의 속성에 있던 초점은 그대로 둔다.
        let hadFocus = workspace.assist.map { FocusOrder.holds($0, in: window) } ?? true
        change { $0.assist = false }
        if hadFocus { returnToDocument() }
    }

    /// 표시가 바뀌었다.
    func showMarks() {
        peeker.hide()
        let marks = pageView.reviewMarks
        marks.isComparing = comparing != nil
        marks.isQuiet = comparing?.report?.isUnrelated == true
        (marks.isOn, marks.opened) = comparing.map { ($0.report?.spots.isEmpty == false, $0.opened) } ?? (assistant?.report != nil, assistant?.opened)
        pageView.setNeedsDisplay(pageView.visibleRect)
    }

    /// 카드나 답이 가리킨 곳을 보인다. 초점은 옮기지 않는다. 겹친 판에 가리면 가리지 않게 굴린다.
    func show(_ from: String, _ to: String) {
        guard trying == nil else { return }
        finishTyping()
        do { try session.select(from: from, to: to) } catch { return say("해당 위치를 찾을 수 없습니다. 이미 삭제되었을 수 있습니다", isUrgent: true) }
        leaveAllPages(restoring: false)
        pageView.refresh()
        guard state.panels.floats, let panel = workspace.assist else { return }
        let hidden = pageView.convert(panel.bounds, from: panel).minX
        // 커서는 바뀐 글의 처음에 있다. 뒤따르는 몇 낱말까지 보이게 한다.
        let place = pageView.viewRect(session.caret).maxX + 120
        if place > hidden { pageView.scroll(CGPoint(x: pageView.visibleRect.minX + place - hidden, y: pageView.visibleRect.minY)) }
    }

    /// 고른 것과, 쓰는 일의 어디쯤인가
    private var assistFocus: (AssistIdea.Focus, DocumentStage) {
        let context = state.context
        let focus: AssistIdea.Focus = switch context.selected.kind {
        case .text: .text
        case .cells: .table
        case .object: context.object?.kind == "table" ? .table : .none
        case .caret: .none
        }
        // 문서 전체를 보므로 문서가 바뀌었을 때만 다시 묻는다.
        // 되돌리면 편집의 수는 그대로여도 글이 달라진다.
        let now = [Int(session.recorded), session.pageCount, state.engine.characters, state.engine.canRedo ? 1 : 0]
        if stage?.at != now { stage = (now, session.stage) }
        return (focus, stage?.now ?? .written)
    }

    /// 고친 곳이 있을 때 문서가 바뀌었다. 긴 문서에서는 세는 데 오래 걸려 손이 쉴 때 한다.
    func readReviewSoon() {
        guard assistant != nil else { return }
        owesReview = true
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readReview), object: nil)
        // 쪽 번호는 글을 치는 동안 따라오지 않아도 된다.
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(renewPlaces), object: nil)
        perform(#selector(renewPlaces), with: nil, afterDelay: 0.6, inModes: [.common])
        if session.pageCount < 60 { readReview() } else { perform(#selector(readReview), with: nil, afterDelay: 0.3, inModes: [.common]) }
    }

    @objc private func renewPlaces() { workspace.assist?.renewPlaces() }

    /// 모양을 입혀 보는 동안에는 셀 수 없다. 그때 물으면 고친 곳이 없는 것으로 보인다.
    @objc private func readReview() {
        guard trying == nil else { return perform(#selector(readReview), with: nil, afterDelay: 0.3, inModes: [.common]) }
        owesReview = false
        assistant?.readReview()
    }

    /// 바뀐 곳으로 가기 전에, 치던 것을 넣고 미뤄 둔 세기를 지금 한다. 앞에서 줄이 늘었으면 옛 주소는 다른 문단이고, 거기서 친 글이 엉뚱한 데 들어간다.
    func renewChanges() {
        finishTyping()
        if owesCount, comparing != nil {
            NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readComparison), object: nil)
            readComparison()
        }
        if owesReview, assistant != nil {
            NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readReview), object: nil)
            readReview()
        }
    }
}
