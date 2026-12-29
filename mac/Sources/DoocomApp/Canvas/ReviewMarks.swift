import AppKit
import DesignSystem
import DoocomKit

/// 종이 위에 얹는 표시. 두컴 AI가 고친 곳이거나, 비교하는 동안에는 견주는 때와 달라진 곳이다. 배치에는 아무것도 넣지 않는다. 지운 글을 본문에 끼우면 쪽 나눔이 거짓이 된다. 인쇄, 내보내기, 쪽 목록은 본문의 그림만 쓰므로 거기에는 나오지 않는다.
///
/// 새로 쓴 글은 옅은 바탕, 글이 빠진 자리는 작은 쐐기, 모양만 바뀐 문단은 왼쪽의 막대다. 번호는 카드의 것과 같다.
@MainActor
final class ReviewMarks {
    /// 카드에서 펼친 곳. 조금 더 진하다.
    var opened: UInt64?
    /// 표시가 있을 수 있는가. 없으면 묻지 않는다.
    var isOn = false { didSet { forget() } }
    /// 비교하는 동안에는 AI의 표시를 가려 둔다.
    var isComparing = false { didSet { if isComparing != oldValue { forget() } } }
    private var known: (pages: ClosedRange<Int>, marks: [ReviewMark])?
    /// 그려 둔 번호들의 자리
    private(set) var badges: [(id: UInt64, rect: CGRect)] = []

    func forget() { (known, badges) = (nil, []) }

    // 종이는 늘 희므로 화면의 밝기를 따르지 않는다. 글자를 덮지 않게 곱한다.
    private static let wash = NSColor(srgbRed: 0.90, green: 0.93, blue: 0.98, alpha: 1)
    private static let deep = NSColor(srgbRed: 0.72, green: 0.81, blue: 0.97, alpha: 1)
    private static let ink = NSColor(srgbRed: 0.11, green: 0.12, blue: 0.14, alpha: 1)
    private static let size: CGFloat = 16

    private func marks(_ view: PageView) -> [ReviewMark] {
        guard isOn, let first = view.visiblePages.first, let last = view.visiblePages.last else { return [] }
        if let known, known.pages == first...last { return known.marks }
        let own = isComparing ? view.session.comparisonMarks(onPages: first...last) : view.session.reviewMarks(onPages: first...last)
        known = (first...last, own)
        return own
    }

    func draw(in view: PageView) {
        badges = []
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        let all = marks(view)
        guard !all.isEmpty else { return }
        context.saveGState()
        context.setBlendMode(.multiply)
        for mark in all where !mark.written.isEmpty {
            (mark.id == opened ? Self.deep : Self.wash).setFill()
            context.addRects(mark.written.map { view.viewRect($0).insetBy(dx: -2, dy: 0) })
            context.fillPath()
        }
        context.restoreGState()
        for mark in all {
            (mark.id == opened ? Self.ink : Self.ink.withAlphaComponent(0.45)).setFill()
            for bar in Self.bars(mark.lines.map(view.viewRect)) { NSBezierPath(roundedRect: bar, xRadius: 1.25, yRadius: 1.25).fill() }
            for cut in mark.cut.map(view.viewRect) {
                // 문단이 통째로 빠졌으면 다음 문단의 위에 있던 것이다. 그 문단에 큰 그림이 있으면 아래 끝은 한참 멀다.
                let at = mark.kind == .removed ? cut.minY : cut.maxY
                let wedge = NSBezierPath()
                wedge.move(to: NSPoint(x: cut.minX - 4, y: at + 4))
                wedge.line(to: NSPoint(x: cut.minX, y: at - 2))
                wedge.line(to: NSPoint(x: cut.minX + 4, y: at + 4))
                wedge.close()
                wedge.fill()
            }
        }
        for mark in all {
            guard let place = Self.anchor(mark, view) else { continue }
            let page = view.pageFrames[(mark.written.first ?? mark.cut.first ?? mark.lines[0]).page]
            let rect = Self.clear(Self.spot(mark, at: place, in: view), of: badges.map(\.rect), in: page)
            badges.append((mark.id, rect))
            Badge.draw(mark.number, in: rect, fill: mark.id == opened ? Self.ink : Self.ink.withAlphaComponent(0.86), ink: .white)
        }
    }

    /// 번호는 글을 가리지 않는 데 둔다. 크기는 확대를 따르지 않는다.
    private static func spot(_ mark: ReviewMark, at place: CGRect, in view: PageView) -> CGRect {
        let line = mark.line.map(view.viewRect) ?? place
        func box(_ height: CGFloat) -> CGSize { CGSize(width: height + CGFloat(String(mark.number).count - 1) * height * 0.38, height: height) }
        guard mark.isInCell else {
            // 줄의 왼쪽 여백. 고친 말의 옆이나 위에 두면 앞의 글자를 가린다.
            let size = box(Self.size)
            return CGRect(origin: CGPoint(x: line.minX - size.width - 3, y: place.midY - size.height / 2), size: size)
        }
        // 칸의 왼쪽은 여백이 아니라 옆 칸이다. 글이 오른쪽에 붙어 앞이 비었으면 거기에, 아니면 두 칸의 글 사이에 작게 둔다.
        let size = box(max(11, min(Self.size, 9 * view.zoom)))
        let isRoomy = mark.startsParagraph && place.minX - line.minX > size.width + 2
        return CGRect(origin: CGPoint(x: isRoomy ? line.minX : line.minX - Self.gap * view.zoom - size.width / 2, y: place.midY - size.height / 2), size: size)
    }

    /// 칸의 글에서 테두리까지. 한글이 처음 주는 안 여백(1.8mm)이다.
    private static let gap: CGFloat = 5.1

    /// 이미 있는 번호와 포개지면 왼쪽으로, 자리가 다하면 아래로 물린다. 포개지면 밑의 것은 보이지도 눌리지도 않는다.
    private static func clear(_ first: CGRect, of taken: [CGRect], in page: CGRect) -> CGRect {
        var own = first
        own.origin.x = max(own.minX, page.minX + 2)
        while taken.contains(where: { $0.insetBy(dx: -0.5, dy: -0.5).intersects(own) }) {
            if own.minX - own.width - 2 >= page.minX + 2 { own.origin.x -= own.width + 2 } else { (own.origin.x, own.origin.y) = (max(first.minX, page.minX + 2), own.minY + own.height + 1) }
        }
        return own
    }

    /// 번호를 붙일 자리: 새 글의 첫 줄, 빠진 자리, 막대의 처음 가운데 있는 것
    private static func anchor(_ mark: ReviewMark, _ view: PageView) -> CGRect? {
        if let own = mark.written.first ?? mark.cut.first { return view.viewRect(own) }
        return bars(mark.lines.map(view.viewRect)).first
    }

    /// 이어진 줄들은 막대 하나로 잇는다.
    static func bars(_ lines: [CGRect]) -> [CGRect] {
        // 단이나 칸이 나란하면 높이가 같은 줄이 번갈아 온다. 왼쪽의 것부터 이어야 끊기지 않는다.
        lines.sorted { ($0.minX, $0.minY) < ($1.minX, $1.minY) }.reduce(into: [CGRect]()) { all, line in
            let bar = CGRect(x: line.minX - 9, y: line.minY, width: 2.5, height: line.height)
            if let last = all.last, abs(last.minX - bar.minX) < 1, bar.minY - last.maxY < line.height { all[all.count - 1] = last.union(bar) } else { all.append(bar) }
        }
    }

    /// 이 점에 있는 번호
    func badge(at point: CGPoint) -> UInt64? { badges.last { $0.rect.insetBy(dx: -3, dy: -3).contains(point) }?.id }
}
