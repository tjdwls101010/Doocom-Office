import AppKit
import DesignSystem
import DoocomKit

/// 종이 위에 얹는 표시. 두컴 AI가 고친 곳이거나, 비교하는 동안에는 견주는 때와 달라진 곳이다. 배치에는 아무것도 넣지 않는다. 지운 글을 본문에 끼우면 쪽 나눔이 거짓이 된다. 인쇄, 내보내기, 쪽 목록은 본문의 그림만 쓰므로 거기에는 나오지 않는다.
///
/// 종이가 말하는 것은 어디인가다: 바뀐 줄은 초록 바탕과 여백의 띠, 빠진 글은 빨간 선과 `−`, 모양만 바뀐 문단은 회색 띠. 무엇이 무엇으로 바뀌었는지는 목록이 말한다.
@MainActor
final class ReviewMarks {
    /// 목록이나 카드에서 펼친 곳. 여기에만 번호가 있다.
    var opened: UInt64?
    /// 표시가 있을 수 있는가. 없으면 묻지 않는다.
    var isOn = false { didSet { forget() } }
    /// 비교하는 동안에는 AI의 표시를 가려 둔다.
    var isComparing = false { didSet { if isComparing != oldValue { forget() } } }
    /// 거의 모두 다른 두 파일이다. 온통 칠하면 아무것도 말하지 않으므로 띠만 둔다.
    var isQuiet = false
    private var known: (pages: ClosedRange<Int>, marks: [ReviewMark])?
    /// 그려 둔 번호의 자리
    private(set) var badges: [(id: UInt64, rect: CGRect)] = []
    /// 누르면 그곳이 골라지는 것들: 여백의 띠와 빨간 선 끝의 `−`. 보이는 그대로다. 넓히면 옆의 여백에서 줄을 고르지 못한다.
    private(set) var hits: [(id: UInt64, rect: CGRect)] = []

    func forget() { (known, badges, hits) = (nil, [], []) }

    // 종이는 늘 희므로 화면의 밝기를 따르지 않는다. 글자를 덮지 않게 곱한다.
    private enum Ink {
        static let added = NSColor(srgbRed: 0.16, green: 0.62, blue: 0.32, alpha: 1)
        static let removed = NSColor(srgbRed: 0.82, green: 0.13, blue: 0.18, alpha: 1)
        static let look = NSColor(srgbRed: 0.50, green: 0.52, blue: 0.55, alpha: 1)
        static let badge = NSColor(srgbRed: 0.11, green: 0.12, blue: 0.14, alpha: 1)
        static let line = NSColor(srgbRed: 0.87, green: 0.95, blue: 0.89, alpha: 1)
        static let word = NSColor(srgbRed: 0.72, green: 0.89, blue: 0.77, alpha: 1)
        /// 대비 증가에서는 띠와 선이 진해진다.
        @MainActor static func strong(_ own: NSColor) -> NSColor { NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? own.blended(withFraction: 0.35, of: .black) ?? own : own }
    }
    private static let size: CGFloat = 16
    /// 글의 왼쪽 끝에서 띠까지와 띠의 폭. 줄 번호는 이보다 바깥에 선다.
    private static let (away, band): (CGFloat, CGFloat) = (9, 3)
    /// 칸의 글에서 테두리까지. 한글이 처음 주는 안 여백(1.8mm)이다.
    private static let gap: CGFloat = 5.1

    private func marks(_ view: PageView) -> [ReviewMark] {
        guard isOn, let first = view.visiblePages.first, let last = view.visiblePages.last else { return [] }
        if let known, known.pages == first...last { return known.marks }
        let own = isComparing ? view.session.comparisonMarks(onPages: first...last) : view.session.reviewMarks(onPages: first...last)
        known = (first...last, own)
        return own
    }

    // MARK: 그리기

    func draw(in view: PageView) {
        (badges, hits) = ([], [])
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        // 새 문서는 온통 새것이라 표시하지 않는다.
        let all = marks(view).filter { $0.kind != .begun }
        guard !all.isEmpty else { return }
        context.saveGState()
        context.setBlendMode(.multiply)
        for mark in all where !isBandOnly(mark) { wash(mark, view, context) }
        context.restoreGState()
        for mark in all {
            if !isBandOnly(mark) { cuts(mark, view) }
            bands(mark, view)
        }
        for mark in all where mark.id == opened { number(mark, view) }
    }

    /// 템플릿을 채운 곳과 거의 모두 다른 파일에서는 띠만 둔다.
    private func isBandOnly(_ mark: ReviewMark) -> Bool { isQuiet || mark.kind == .filled }

    /// 바뀐 줄의 바탕과, 그 안에서 바뀐 낱말의 전체
    private func wash(_ mark: ReviewMark, _ view: PageView, _ context: CGContext) {
        let rows = mark.rows.filter(\.isWritten)
        guard !rows.isEmpty else { return }
        Ink.line.setFill()
        context.addRects(rows.map { view.viewRect($0.place).insetBy(dx: -2, dy: 0) })
        context.fillPath()
        // 줄이 온통 새 글이면 낱말을 한 겹 더 칠해도 가리키는 것이 없다.
        let mixed = rows.filter { row in !row.changes.allSatisfy { mark.changes[$0].map { $0.before.isEmpty && $0.head.isEmpty && $0.tail.isEmpty } ?? false } }
        Ink.word.setFill()
        context.addRects(mark.words.filter { word in mixed.contains { $0.place.page == word.page && $0.place.rect.insetBy(dx: -1, dy: -1).contains(CGPoint(x: word.rect.midX, y: word.rect.midY)) } }.map(view.viewRect))
        context.fillPath()
    }

    /// 글이 빠진 자리: 글 가운데면 세로선, 문단이 통째로면 두 문단 사이의 가로선
    private func cuts(_ mark: ReviewMark, _ view: PageView) {
        let ink = Ink.strong(Ink.removed)
        ink.setFill()
        // 문단이 통째로 빠진 자리는 `cut`에도 너비 없는 네모로 들어 있다. 가로선이 말하므로 세로선은 긋지 않는다.
        let gaps = mark.gone.map { view.viewRect($0.place).insetBy(dx: -2, dy: -2) }
        for cut in mark.cut.map(view.viewRect) where !gaps.contains(where: { $0.contains(CGPoint(x: cut.minX, y: cut.midY)) }) {
            CGRect(x: cut.minX - 0.75, y: cut.minY, width: 1.5, height: cut.height).fill()
            // 줄 사이에 두어 제 줄과 윗줄의 글을 가리지 않는다. 줄여 보면 줄 사이도 좁아지므로 함께 작아진다.
            let scale = min(1, view.zoom)
            pill(CGRect(x: cut.minX - 4 * scale, y: cut.minY - 5 * scale, width: 8 * scale, height: 5.5 * scale), ink)
        }
        for gone in mark.gone {
            let line = view.viewRect(gone.place)
            let y = gone.isAbove ? line.minY : line.maxY
            ink.setFill()
            CGRect(x: line.minX - 2, y: y - 0.75, width: line.width + 4, height: 1.5).fill()
            // 본문의 오른쪽 여백이면 글을 가리지 않는다. 칸과 왼쪽 단에는 여백이 없어 선 위에 작게 두고, 글과 겹치므로 누를 곳으로 삼지 않는다.
            let body = view.session.paper(ofPage: gone.place.page)?.body.rect.maxX ?? .infinity
            if !gone.isInside, gone.place.rect.maxX > body - 4 {
                let end = CGRect(x: line.maxX + 3, y: y - 5, width: 16, height: 10)
                pill(end, ink)
                hits.append((mark.id, end))
            } else {
                let scale = min(1, view.zoom)
                pill(CGRect(x: line.maxX - 8 * scale, y: y - 2.5 * scale, width: 9 * scale, height: 5 * scale), ink)
            }
        }
    }

    /// 빨간 알약 안의 흰 `−`
    private func pill(_ rect: CGRect, _ ink: NSColor) {
        ink.setFill()
        NSBezierPath(roundedRect: rect, xRadius: rect.height / 2, yRadius: rect.height / 2).fill()
        NSColor.white.setFill()
        let width = rect.width * 0.45
        CGRect(x: rect.midX - width / 2, y: rect.midY - 0.6, width: width, height: 1.2).fill()
    }

    /// 여백의 띠. 칸에는 여백이 없어 안 여백에 가늘게 두고, 표의 경계와 겹치므로 누를 곳으로 삼지 않는다.
    private func bands(_ mark: ReviewMark, _ view: PageView) {
        // 표를 통째로 더하면 문단은 본문에 있고 글은 칸에 있다. 칸 안인지는 줄마다 본다.
        let groups: [([(PagePlace, Bool)], NSColor)] = [
            (mark.lines.map { ($0, mark.isInCell) }, Ink.look), (mark.rows.filter(\.isWritten).map { ($0.place, $0.isInside) }, Ink.added), (mark.rows.filter { !$0.isWritten }.map { ($0.place, $0.isInside) }, Ink.removed),
        ]
        for (places, ink) in groups {
            Ink.strong(ink).setFill()
            for isInside in [false, true] {
                for bar in Self.bars(places.filter { $0.1 == isInside }.map { view.viewRect($0.0) }, isInCell: isInside, zoom: view.zoom) {
                    NSBezierPath(roundedRect: bar, xRadius: bar.width / 2, yRadius: bar.width / 2).fill()
                    if !isInside { hits.append((mark.id, bar)) }
                }
            }
        }
    }

    /// 이어진 줄들은 띠 하나로 잇는다.
    static func bars(_ lines: [CGRect], isInCell: Bool, zoom: CGFloat) -> [CGRect] {
        let (away, width) = isInCell ? (min(Self.away, gap * zoom * 0.75), min(2, gap * zoom * 0.4)) : (Self.away, band)
        // 단이나 칸이 나란하면 높이가 같은 줄이 번갈아 온다. 왼쪽의 것부터 이어야 끊기지 않는다.
        var (all, last): ([CGRect], CGRect?) = ([], nil)
        for line in lines.sorted(by: { ($0.minX, $0.minY) < ($1.minX, $1.minY) }) {
            let bar = CGRect(x: line.minX - away, y: line.minY, width: width, height: line.height)
            // 그림이 든 키 큰 줄이 섞여도, 사이에 바뀌지 않은 줄이 들어갈 만큼 떨어졌으면 잇지 않는다.
            if let last, let own = all.last, abs(own.minX - bar.minX) < 1, bar.minY - own.maxY < min(last.height, line.height) { all[all.count - 1] = own.union(bar) } else { all.append(bar) }
            last = line
        }
        return all
    }

    // MARK: 번호

    /// 고른 곳의 번호. 띠의 바깥에 둔다. 크기는 확대를 따르지 않는다.
    private func number(_ mark: ReviewMark, _ view: PageView) {
        guard let place = Self.anchor(mark) else { return }
        let own = view.viewRect(place)
        let page = view.pageFrames[place.page]
        var rect = Self.spot(mark, at: own, in: view)
        rect.origin.x = max(rect.minX, page.minX + 2)
        badges.append((mark.id, rect))
        Badge.draw(mark.number, in: rect, fill: Ink.badge, ink: .white)
    }

    private static func spot(_ mark: ReviewMark, at place: CGRect, in view: PageView) -> CGRect {
        let line = mark.line.map(view.viewRect) ?? place
        func box(_ height: CGFloat) -> CGSize { CGSize(width: height + CGFloat(String(mark.number).count - 1) * height * 0.38, height: height) }
        guard mark.isInCell else {
            let size = box(Self.size)
            return CGRect(origin: CGPoint(x: line.minX - away - 2 - size.width, y: place.midY - size.height / 2), size: size)
        }
        // 칸의 왼쪽은 여백이 아니라 옆 칸이다. 글이 오른쪽에 붙어 앞이 비었으면 거기에, 아니면 두 칸의 글 사이에 작게 둔다.
        let size = box(max(11, min(Self.size, 9 * view.zoom)))
        let isRoomy = mark.startsParagraph && place.minX - line.minX > size.width + 2
        return CGRect(origin: CGPoint(x: isRoomy ? line.minX : line.minX - gap * view.zoom - size.width / 2, y: place.midY - size.height / 2), size: size)
    }

    /// 번호를 붙일 자리: 새 글의 첫 줄, 빠진 자리, 띠의 처음 가운데 있는 것
    private static func anchor(_ mark: ReviewMark) -> PagePlace? { mark.written.first ?? mark.cut.first ?? mark.rows.first?.place ?? mark.gone.first?.place ?? mark.lines.first }

    // MARK: 누르기

    /// 이 점에 있는 번호
    func badge(at point: CGPoint) -> UInt64? { badges.last { $0.rect.insetBy(dx: -3, dy: -3).contains(point) }?.id }
    /// 이 점에 있는 띠나 `−`
    func hit(at point: CGPoint) -> UInt64? { hits.last { $0.rect.contains(point) }?.id }
}
