import AppKit
import DesignSystem

/// 한 쪽씩 넘겨 보기. 줄(한 쪽이나 한 짝)마다 적어도 화면 높이만큼의 칸을 주고, 스크롤을 지금 칸 안에 가둔다. 쪽의 자리는 그대로라 누르기와 표시는 달라지지 않는다.
///
/// 가둔 채로 다른 쪽으로 가라고 하면 제자리에 멈춘다. 그래서 코드가 하는 이동은 모두 칸을 먼저 바꾼다(`scroll(_:)`, `reveal`, `keep`).
@MainActor
struct PageCells {
    var isOn = false
    /// 칸마다의 위끝과 높이
    var all: [(top: CGFloat, height: CGFloat)] = []
    /// 지금 칸
    var now = 0
    /// 트랙패드로 민 한 번의 몸짓. 끝에 닿은 채 시작했는가, 얼마나 밀었는가, 이미 넘겼는가
    fileprivate var push: (top: Bool, bottom: Bool, by: CGFloat, hasTurned: Bool)?
    /// 단계가 없는 보통 휠이 마지막으로 돈 때
    fileprivate var lastNotch: TimeInterval = 0
    /// 끌어다 끝에 머물기 시작한 때
    fileprivate var edge: (way: Int, since: TimeInterval)?

    /// 이 높이가 든 칸
    func index(at y: CGFloat) -> Int { all.lastIndex { $0.top <= y + 1 } ?? 0 }

    /// 화면의 위끝이 있을 수 있는 범위
    func range(height: CGFloat) -> ClosedRange<CGFloat>? {
        guard all.indices.contains(now) else { return nil }
        return all[now].top...max(all[now].top, all[now].top + all[now].height - height)
    }
}

extension PageView {
    /// 화면을 지금 칸 안에 가둔다. 스크롤 막대의 손잡이를 잡고 있으면 그 자리의 칸으로 간다.
    func confined(_ bounds: CGRect) -> CGRect {
        guard cells.isOn, !cells.all.isEmpty else { return bounds }
        if (enclosingScrollView?.verticalScroller as? HeldScroller)?.isHeld == true { cells.now = cells.index(at: bounds.midY) }
        guard let range = cells.range(height: bounds.height) else { return bounds }
        return CGRect(origin: CGPoint(x: bounds.minX, y: min(max(bounds.minY, range.lowerBound), range.upperBound)), size: bounds.size)
    }

    /// 다른 칸으로 간다. 뒤로 갈 때는 그 칸의 아래끝부터 보인다. 갈 칸이 없으면 거짓이다.
    @discardableResult
    func turn(to next: Int, atEnd: Bool = false) -> Bool {
        guard cells.isOn, cells.all.indices.contains(next) else { return false }
        let old = cells.now
        cells.now = next
        show(atEnd: atEnd)
        // 크기가 다른 쪽이면 창에 다시 맞춘다. 넘겨 보기에서는 한 칸만 보이므로 읽던 글이 튀지 않는다.
        if fit != .none, old != next, rows.indices.contains(old), rows.indices.contains(next), rows[old].map(session.pageSize) != rows[next].map(session.pageSize) {
            refit()
            show(atEnd: atEnd)
        }
        return true
    }

    /// 지금 칸의 위끝이나 아래끝으로 화면을 옮긴다.
    private func show(atEnd: Bool) {
        guard let clip = enclosingScrollView?.contentView, let range = cells.range(height: clip.bounds.height) else { return }
        var x = clip.bounds.minX
        // 확대해 오른쪽 쪽을 보다가 홀로 놓인 왼쪽 쪽으로 오면 빈 책상만 보인다.
        let paper = rows[cells.now].map { pageFrames[$0] }.reduce(CGRect.null) { $0.union($1) }
        if paper.maxX <= x + Self.gap || paper.minX >= clip.bounds.maxX - Self.gap { x = max(0, min(paper.minX - Self.gap, bounds.maxX - clip.bounds.width)) }
        clip.scroll(to: CGPoint(x: x, y: atEnd ? range.upperBound : range.lowerBound))
        enclosingScrollView?.reflectScrolledClipView(clip)
    }

    /// 한 화면만큼 가되, 칸의 끝이면 다음 칸으로 간다. 넘겼으면 참이다.
    func stepPage(_ way: CGFloat) -> Bool {
        guard let range = cells.range(height: visibleRect.height) else { return false }
        let isAtEnd = way > 0 ? visibleRect.minY >= range.upperBound - 1 : visibleRect.minY <= range.lowerBound + 1
        guard isAtEnd else {
            scroll(CGPoint(x: visibleRect.minX, y: min(max(visibleRect.minY + max(40, visibleRect.height - 60) * way, range.lowerBound), range.upperBound)))
            return false
        }
        return turn(to: cells.now + (way > 0 ? 1 : -1), atEnd: way < 0)
    }

    /// 굴린 것이 쪽을 넘기는가. 참이면 화면을 굴리지 않는다.
    ///
    /// 끝에 닿은 뒤 **새로 시작한** 한 번에 한 칸이다. 세게 밀어 미끄러지는 것(관성)이나 휠을 빨리 돌린 것이 여러 쪽을 지나가면 읽던 곳을 잃는다.
    func turns(by delta: CGPoint, _ phase: NSEvent.Phase, _ momentum: NSEvent.Phase, at time: TimeInterval) -> Bool {
        guard cells.isOn, let range = cells.range(height: visibleRect.height) else { return false }
        let ends = (top: visibleRect.minY <= range.lowerBound + 0.5, bottom: visibleRect.minY >= range.upperBound - 0.5)
        if phase.contains(.began) || phase.contains(.mayBegin) { cells.push = (ends.top, ends.bottom, 0, false) }
        // 끝에서 떠났다 돌아온 것은 끝에서 시작한 몸짓이 아니다.
        if !ends.top { cells.push?.top = false }
        if !ends.bottom { cells.push?.bottom = false }
        guard abs(delta.y) > abs(delta.x) else { return false }
        let way = delta.y < 0 ? 1 : -1
        let isAtEnd = way > 0 ? ends.bottom : ends.top
        if momentum != [] { return isAtEnd || cells.push?.hasTurned == true }
        guard phase != [] else {
            defer { cells.lastNotch = time }
            if isAtEnd, time - cells.lastNotch >= 0.25 { turn(to: cells.now + way, atEnd: way < 0) }
            return isAtEnd
        }
        guard var push = cells.push, !push.hasTurned else { return cells.push?.hasTurned == true || isAtEnd }
        guard way > 0 ? push.bottom : push.top else { return isAtEnd }
        push.by += delta.y
        push.hasTurned = abs(push.by) > 24
        cells.push = push
        if push.hasTurned { turn(to: cells.now + way, atEnd: way < 0) }
        return true
    }

    /// 끌던 것을 화면의 끝에 0.5초 두면 다음 칸으로 넘어간다. 아직 넘길 칸이 있으면 참이고, 부른 쪽이 잠시 뒤에 또 부른다.
    func holdsEdge(_ way: Int) -> Bool {
        guard cells.isOn, way != 0, cells.all.indices.contains(cells.now + way) else {
            cells.edge = nil
            return false
        }
        let now = ProcessInfo.processInfo.systemUptime
        guard let edge = cells.edge, edge.way == way else {
            cells.edge = (way, now)
            return true
        }
        guard now - edge.since >= 0.5 else { return true }
        cells.edge = (way, now)
        turn(to: cells.now + way, atEnd: way < 0)
        return true
    }

    func leavesEdge() { cells.edge = nil }

    /// 끄는 동안 화면이 따라온다. 더 갈 데가 남았으면 참이다.
    func followsDrag(with event: NSEvent) -> Bool {
        if autoscroll(with: event) {
            leavesEdge()
            return true
        }
        let y = convert(event.locationInWindow, from: nil).y
        return holdsEdge(y >= visibleRect.maxY ? 1 : y <= visibleRect.minY ? -1 : 0)
    }
}

/// 본문을 지금 칸 안에 가두는 스크롤 화면
final class PageClip: NSClipView {
    override func constrainBoundsRect(_ proposedBounds: NSRect) -> NSRect {
        let own = super.constrainBoundsRect(proposedBounds)
        return (documentView as? PageView)?.confined(own) ?? own
    }
}

/// 손잡이나 막대를 누르고 있는 동안을 아는 스크롤 막대
final class HeldScroller: NSScroller {
    var isHeld = false
    override class var isCompatibleWithOverlayScrollers: Bool { true }
    override func mouseDown(with event: NSEvent) {
        isHeld = true
        defer { isHeld = false }
        super.mouseDown(with: event)
    }
}
