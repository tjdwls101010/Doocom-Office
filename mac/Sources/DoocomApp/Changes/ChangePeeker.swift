import AppKit
import DesignSystem
import DoocomKit

/// 이전 글의 판을 띄우고 거두는 일. 문서 윈도우마다 하나다.
///
/// 판은 본문(`PageView`)이 아니라 `WorkspaceView` 위에 있다. 본문에 두면 굴림에 잘린다. 되돌리기와 수락은 목록의 단추가 부르는 것과 같은 함수다.
@MainActor
final class ChangePeeker: NSObject {
    /// 판이 뜬 길. 초점을 어디에 두는지가 다르다.
    enum Way { case hover, keys, bar }

    private weak var owner: DocumentWindowController?
    private(set) var panel: ChangePeek?
    /// 판이 말하는 곳
    private(set) var shown: ReviewMarks.Place?
    /// 마우스가 머무는 곳. 잠깐 머물면 뜬다.
    private var wanted: ReviewMarks.Place?
    /// 판을 띄우거나 띄우려 한 때 그 줄이 놓여 있던 화면의 자리
    private var line = CGRect.zero
    /// 판을 띄운 때 본문이 보이던 자리. 종이가 윈도우보다 크면 윈도우를 줄여도 줄은 그 자리에 있다.
    private var stage = CGRect.zero
    /// 우리가 굴리는 동안에는 지지 않는다.
    private var isGoing = false
    /// 앞뒤로 가서 뜬 판이면, 마우스가 거기에 가장 가까이 온 거리. 마우스는 앞의 자리에 있으므로 판으로 오는 동안 지지 않는다. 판에 들어왔다 나가거나 멀어지면 풀린다.
    private var held: CGFloat?
    /// 판을 띄운 때의 배율. 확대해도 그 줄이 같은 자리에 있을 수 있다.
    private var zoom: CGFloat = 0

    /// 마지막으로 글쇠를 누른 때의 마우스의 자리. 치는 동안 배치가 바뀌면 움직이지 않은 마우스도 새로 온 것처럼 알려 온다. 정말 움직일 때까지 다시 띄우지 않는다.
    private var resting: (at: CGPoint, reach: CGFloat)?
    static var mouse: () -> CGPoint = { NSEvent.mouseLocation }

    /// 스치고 지나갈 때 번쩍거리지 않을 만큼과, 줄에서 판으로 건너갈 만큼
    static var (dwell, grace): (TimeInterval, TimeInterval) = (0.3, 0.3)

    init(_ owner: DocumentWindowController) { self.owner = owner }

    // MARK: 마우스

    /// 마우스가 본문의 이 자리에 있다. 바뀐 곳이 아니면 `nil`이다.
    func hover(_ place: ReviewMarks.Place?) {
        // 글쇠로 다니는 중이면 마우스가 판을 바꾸지 않는다. 초점이 있던 판을 떼면 이어 누른 글쇠가 갈 데가 없다.
        guard let owner, !isUnderPanel(owner), !holdsFocus else { return }
        if let resting {
            guard hypot(Self.mouse().x - resting.at.x, Self.mouse().y - resting.at.y) > resting.reach else { return }
            self.resting = nil
        }
        guard let place, NSEvent.pressedMouseButtons == 0, owner.canPeek else { return leave() }
        if place.isSame(as: shown) {
            // 줄로 돌아왔다.
            cancel()
            return
        }
        guard !place.isSame(as: wanted) else { return }
        cancel()
        wanted = place
        if panel == nil { (line, zoom) = (owner.pageView.convert(place.rect, to: owner.workspace), owner.pageView.zoom) }
        perform(#selector(showWanted), with: nil, afterDelay: Self.dwell, inModes: [.common])
    }

    /// 본문은 판에 가려도 마우스의 자리를 받는다. 판 위에 있으면 밑의 줄을 가리킨 것이 아니다.
    func isUnderPanel(_ owner: DocumentWindowController) -> Bool {
        guard let window = owner.window else { return false }
        // 좁은 윈도우에서는 두컴 AI의 판도 본문 위에 겹쳐 뜬다.
        let floating = owner.state.panels.floats ? owner.workspace.assist : nil
        return [panel, floating].contains { (own: NSView?) in own.map { !$0.isHidden && $0.bounds.contains($0.convert(window.mouseLocationOutsideOfEventStream, from: nil)) } ?? false }
    }

    private func leave() {
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(showWanted), object: nil)
        wanted = nil
        guard panel != nil, !holdsFocus else { return }
        if let nearest = held {
            let now = distance
            held = min(nearest, now)
            guard now > nearest + 60 else { return }
            held = nil
        }
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(hide), object: nil)
        perform(#selector(hide), with: nil, afterDelay: Self.grace, inModes: [.common])
    }

    /// 마우스에서 판까지
    private var distance: CGFloat {
        guard let panel, let window = panel.window else { return 0 }
        let (own, at) = (window.convertToScreen(panel.convert(panel.bounds, to: nil)), Self.mouse())
        return hypot(max(own.minX - at.x, 0, at.x - own.maxX), max(own.minY - at.y, 0, at.y - own.maxY))
    }

    private func cancel() {
        NSObject.cancelPreviousPerformRequests(withTarget: self)
        wanted = nil
    }

    @objc private func showWanted() {
        guard let wanted, let owner, owner.canPeek, NSEvent.pressedMouseButtons == 0 else {
            // 끝난 뒤에 같은 줄에서 움직이면 다시 센다.
            self.wanted = nil
            return
        }
        show(wanted, .hover)
    }

    // MARK: 띄우기와 거두기

    private var holdsFocus: Bool { panel.map { FocusOrder.holds($0, in: owner?.window) } ?? false }

    /// 앞이나 뒤의 곳으로 가서 거기에 띄운다. 판이 떠 있으면 판의 곳에서 센다.
    func go(_ way: Int, _ from: Way) {
        guard let owner else { return }
        // 모양을 입혀 보는 동안에는 새로 세지 못한다.
        if let trying = owner.trying { return trying.comeForward() }
        // 판의 단추를 눌렀으면 초점은 있던 데 그대로다.
        let from: Way = panel != nil && from == .hover && holdsFocus ? .keys : from
        isGoing = true
        owner.renewChanges()
        isGoing = false
        let spots = owner.changes
        guard !spots.isEmpty else {
            hide()
            return NSSound.beep()
        }
        let here = shown.flatMap { own in spots.firstIndex { $0.ids.contains(own.id) } } ?? spots.firstIndex { $0.id == owner.openedChange }
        let next = here.map { ($0 + way + spots.count) % spots.count } ?? owner.nearestChange(way)
        isGoing = true
        owner.openChange(spots[next])
        isGoing = false
        owner.pageView.layoutSubtreeIfNeeded()
        show(owner.pageView.reviewMarks.place(of: spots[next].id, in: owner.pageView), from)
        // 마우스는 앞의 자리에 있다. 거기서 조금 움직인 것은 앞의 줄로 돌아가려는 것이 아니다.
        (held, resting) = (distance, (Self.mouse(), 24))
    }

    func show(_ place: ReviewMarks.Place, _ way: Way) {
        guard let owner, let spot = owner.changes.first(where: { $0.ids.contains(place.id) }), let index = owner.changes.firstIndex(where: { $0.id == spot.id }) else { return hide() }
        cancel()
        held = nil
        panel?.removeFromSuperview()
        let mark = owner.pageView.reviewMarks.mark(place.id, in: owner.pageView)
        // 종이에 자리가 없으면 그 줄에 든 토막도 없다. 목록에 있는 것을 보인다.
        let changes = place.changes.isEmpty ? spot.changes : place.changes.compactMap { mark?.changes[$0] }
        var groups = changes.enumerated().map { nth, change in DiffLine.of(change, isApart: nth > 0) }
        if groups.isEmpty { groups = [[DiffLine(sign: .plain, body: ReviewWords.summary(spot, isFile: owner.comparing?.isFile == true))]] }
        let spoken = changes.isEmpty ? ReviewWords.spoken(spot, isFile: owner.comparing?.isFile == true, acts: nil) : ReviewWords.spoken(spot, showing: changes)
        let own = ChangePeek(groups, place: "\(index + 1) / \(owner.changes.count)", spoken: spoken, onPlace: { [weak self] in
            self?.hide()
            self?.owner?.revealChange(place.id)
        }, onGo: { [weak self] in self?.go($0, .hover) }, deeds: deeds(place.id, spot))
        own.onHover = { [weak self] isInside in if isInside {
            self?.cancel()
            self?.held = nil
        } else { self?.leave() } }
        (panel, shown, line, stage, zoom) = (own, place, owner.pageView.convert(place.rect, to: owner.workspace), owner.workspace.paperRoom, owner.pageView.zoom)
        owner.workspace.float(own, near: line, clearing: place.table.map { owner.pageView.convert($0, to: owner.workspace) })
        if way == .keys { owner.window?.makeFirstResponder(own.next) }
        if way != .hover { Announcer.say(spoken, from: own) }
    }

    /// 본문이 굴렀거나 배율이나 윈도우의 크기가 바뀌었을 수 있다. 배치를 다시 해도 불리므로 그 줄이 정말 옮겨 갔는지 본다.
    func scrolled() {
        guard let place = shown ?? wanted, let owner else { return }
        func isSame(_ one: CGRect, _ other: CGRect) -> Bool { abs(one.minX - other.minX) < 0.5 && abs(one.minY - other.minY) < 0.5 && abs(one.width - other.width) < 0.5 && abs(one.height - other.height) < 0.5 }
        // 뜨려던 것도 그만둔다. 마우스는 이제 다른 줄 위에 있다.
        if owner.pageView.zoom != zoom || !isSame(owner.pageView.convert(place.rect, to: owner.workspace), line) || shown != nil && !isSame(owner.workspace.paperRoom, stage) { hide() }
    }

    /// 두컴 AI나 터미널이 문서를 고치는 동안에도 초점이 있던 판은 남긴다. 거두면 다음을 누르려던 스페이스가 문서에 들어간다. 보던 곳이 없어졌으면 그 자리에 온 다음 곳이고, 하나도 없으면 초점은 문서로 가지 않는다.
    func keeping(_ work: () -> Void) {
        guard let owner, let window = owner.window, holdsFocus, let id = shown?.id else { return work() }
        let at = owner.changes.firstIndex { $0.ids.contains(id) } ?? 0
        let title = (window.firstResponder as? NSView)?.accessibilityLabel()
        work()
        guard panel == nil else { return }
        owner.renewChanges()
        let spots = owner.changes
        guard let spot = spots.first(where: { $0.ids.contains(id) }) ?? spots.dropFirst(at).first ?? spots.last else {
            if owner.comparing == nil, let assist = owner.workspace.assist, !assist.isHidden { return assist.takeFocus() }
            window.makeFirstResponder(nil)
            return
        }
        owner.pageView.layoutSubtreeIfNeeded()
        show(owner.pageView.reviewMarks.place(of: spot.id, in: owner.pageView), .keys)
        // 되돌리기에 있던 초점은 같은 곳의 되돌리기에 있다. 다른 곳이 되었으면 누르기 쉬운 '다음'이 안전하다.
        guard spot.ids.contains(id), let button = panel?.stops.first(where: { $0.accessibilityLabel() == title }) else { return }
        window.makeFirstResponder(button)
    }

    @objc func hide() {
        cancel()
        guard !isGoing, let own = panel else { return }
        let hadFocus = holdsFocus
        (panel, shown) = (nil, nil)
        own.removeFromSuperview()
        if hadFocus { owner?.returnToDocument() }
    }

    // MARK: 할 일

    /// 종이의 표시는 첫 번호만 안다. 누르는 순간의 보고서에서 그 번호가 든 곳을 찾아, 함께 되돌아가는 것까지 넘긴다.
    private func deeds(_ id: UInt64, _ spot: ReviewSpot) -> [ChangePeek.Deed] {
        guard let owner else { return [] }
        func act(_ work: @escaping @MainActor (DocumentWindowController, ReviewSpot) -> Void) -> @MainActor () -> Void {
            { [weak self] in
                guard let self else { return }
                let spot = self.owner?.changes.first { $0.ids.contains(id) }
                self.hide()
                guard let owner = self.owner, let spot else { return }
                // 커서는 다른 데 있을 수 있다. 그리로 굴러가면 보던 자리를 잃는다.
                let at = owner.pageView.visibleRect.origin
                work(owner, spot)
                owner.pageView.layoutSubtreeIfNeeded()
                owner.pageView.scroll(at)
            }
        }
        if let comparing = owner.comparing {
            // 다른 파일의 글을 이 문서로 가져오지는 않는다.
            return comparing.isFile ? [] : [.init(title: ComparePane.title, refusal: spot.canRevert ? nil : ComparePane.refusal, act: act { $0.revertDifference($1) })]
        }
        return [
            .init(title: "되돌리기", refusal: spot.canRevert ? nil : ChangeRow.refusal(spot), act: act { $0.assistant?.revert([$1]) }),
            .init(title: "수락", isPrimary: true, act: act { $0.assistant?.accept([$1]) }),
        ]
    }

    // MARK: 글쇠

    /// 판이 떠 있는 동안의 글쇠와 누르기. 참이면 다 쓴 것이다. 윈도우가 초점이 있는 뷰보다 먼저 묻는다: ⎋를 받는 곳이 본문, 띠, 사이드바, 찾기, 속성, 두컴 AI로 많고, AI가 답하는 중에 ⎋는 답을 멈춘다.
    func takes(_ event: NSEvent) -> Bool {
        // 판이 없던 때 친 것도 센다. 마우스를 바뀐 줄에 두고 치는 동안에도 뜨지 않아야 한다.
        defer { if event.type == .keyDown, self.panel == nil { cancel(); resting = (Self.mouse(), 3) } }
        guard let panel, let owner, let window = owner.window else { return false }
        if [.leftMouseDown, .rightMouseDown].contains(event.type) {
            if !panel.bounds.contains(panel.convert(event.locationInWindow, from: nil)) { hide() }
            return false
        }
        guard event.type == .keyDown else { return false }
        // 조합 중인 글자가 있으면 입력기가 먼저다.
        if (window.firstResponder as? NSTextInputClient)?.hasMarkedText() == true {
            if event.keyCode != 0x35 { hide() }
            return false
        }
        if event.keyCode == 0x35 {
            hide()
            return true
        }
        guard event.modifierFlags.isDisjoint(with: [.command, .control]) else { return false }
        /// Tab, Return, 스페이스, 화살표
        let steers = [0x30, 0x24, 0x4C, 0x31, 0x7B, 0x7C, 0x7D, 0x7E].contains(event.keyCode)
        if holdsFocus {
            guard !steers else { return false }
            // 판에 초점이 있어도 친 글은 문서의 것이다.
            hide()
            window.makeFirstResponder(owner.pageView)
            owner.pageView.keyDown(with: event)
            return true
        }
        if !(steers && FocusOrder.holds(owner.workspace.compareBar, in: window)) { hide() }
        return false
    }
}

extension DocumentWindowController {
    /// 지금 다니는 바뀐 곳들. 비교하는 동안에는 비교의 것, 아니면 두컴 AI의 확인할 곳이다. 목록의 차례다.
    var changes: [ReviewSpot] { comparing != nil ? comparing?.report?.spots ?? [] : assistant?.report.map(ReviewWords.ordered) ?? [] }
    var openedChange: UInt64? { comparing != nil ? comparing?.opened : assistant?.opened }

    /// 모양을 입혀 보거나, 끌거나, 조합하는 중에는 뜨지 않는다.
    var canPeek: Bool { trying == nil && !pageView.handles.isDragging && !pageView.hasMarkedText() && !workspace.isPaletteOpen && !options.allPages }

    /// 목록에서 그곳을 고르고 본문을 그리로 옮긴다. 닫아 둔 판을 열지는 않는다.
    func openChange(_ spot: ReviewSpot) {
        if comparing != nil { return openDifference(spot) }
        assistant?.opened = spot.id
        workspace.assist?.open(spot)
        guard workspace.assist == nil else { return }
        assistant?.onMarks()
        let place = spot.written.first?.first ?? spot.cut.first ?? spot.at
        show(place, place)
    }

    /// 판의 '1 / 4'를 눌렀다. 목록에서 그곳을 보인다.
    func revealChange(_ id: UInt64) { pageView(pageView, opensMark: id) }

    func nearestChange(_ way: Int) -> Int {
        let (page, all) = (state.page, changes)
        return way > 0 ? all.firstIndex { ($0.page ?? 0) >= page } ?? 0 : all.lastIndex { ($0.page ?? 0) <= page } ?? all.count - 1
    }
}
