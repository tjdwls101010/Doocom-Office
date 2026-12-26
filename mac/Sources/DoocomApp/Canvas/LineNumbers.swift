import AppKit
import DoocomKit

/// 여백에 보이는 본문의 줄 번호. 번호와 자리는 엔진이 세고(`line_numbers`), 상태줄의 줄과 같다. 화면에만 얹으므로 저장, 인쇄, 내보내기, 쪽 목록에는 나오지 않고, 화면을 읽어 주는 기능도 본문만 읽는다.
@MainActor
final class LineNumbers {
    var isOn = false
    private var known: [Int: [NumberedLine]] = [:]

    func forget() { known = [:] }

    private func lines(_ page: Int, _ view: PageView) -> [NumberedLine] {
        if let own = known[page] { return own }
        let own = view.session.lineNumbers(onPage: page)
        known[page] = own
        return own
    }

    /// 종이는 늘 희므로 화면의 밝기를 따르지 않는다. 글보다 옅지만 흰 종이에서 읽힌다(대비 4.8).
    private static let ink = NSColor(srgbRed: 0.43, green: 0.45, blue: 0.48, alpha: 1)
    /// 단의 왼쪽 끝에서 번호까지. 두컴 AI가 문단 옆에 긋는 막대(9pt)를 비켜 선다. 좁으면 글에 붙지 않을 만큼만 띄운다.
    private static let (gap, least): (CGFloat, CGFloat) = (12, 4)

    /// 글을 따라 커지되 본문보다 튀지 않는다.
    static func font(_ zoom: CGFloat) -> NSFont { .monospacedDigitSystemFont(ofSize: min(max(7.5 * zoom, 7), 12), weight: .regular) }

    /// 한 쪽의 번호들. 왼쪽이 좁거나 줄이 번호보다 촘촘하면 다섯 줄마다만 두고, 그래도 앞 단이나 종이 밖으로 나갈 것은 두지 않는다. `taken`은 두컴 AI의 번호이고, 겹치면 그 왼쪽으로 비킨다.
    static func places(_ lines: [NumberedLine], zoom: CGFloat, origin: CGPoint, avoiding taken: [CGRect]) -> [(number: Int, rect: CGRect)] {
        let font = font(zoom)
        let sizes = Dictionary(uniqueKeysWithValues: (1...4).map { ($0, NSAttributedString(string: String(repeating: "0", count: $0), attributes: [.font: font]).size()) })
        func size(_ number: Int) -> CGSize { sizes[String(number).count] ?? .zero }
        let widest = size(lines.last?.number ?? 0).width
        // 높이의 위아래에는 글자가 없는 자리가 있어 조금 겹쳐도 읽힌다.
        let isDense = zip(lines, lines.dropFirst()).contains { $0.left == $1.left && 0 < $1.baseline - $0.baseline && ($1.baseline - $0.baseline) * zoom < size(1).height * 0.75 }
        let badges = taken.sorted { $0.minX > $1.minX }
        return lines.compactMap { line in
            let (size, room) = (size(line.number), line.room * zoom)
            let isRoomy = room >= widest + gap + 2
            guard isRoomy && !isDense || line.number % 5 == 0 else { return nil }
            var rect = CGRect(x: origin.x + line.left * zoom - (isRoomy ? gap : least) - size.width, y: origin.y + line.baseline * zoom - font.ascender, width: size.width, height: size.height)
            for own in badges where own.minY < rect.maxY && own.maxY > rect.minY && own.insetBy(dx: -1, dy: 1).intersects(rect) { rect.origin.x = own.minX - 2 - rect.width }
            return rect.minX >= origin.x + (line.left - line.room) * zoom + 1 ? (line.number, rect) : nil
        }
    }

    func draw(in view: PageView, _ dirty: CGRect) {
        guard isOn else { return }
        let taken = view.reviewMarks.badges.map(\.rect)
        for page in view.visiblePages {
            let frame = view.pageFrames[page]
            for own in Self.places(lines(page, view), zoom: view.zoom, origin: frame.origin, avoiding: taken.filter(frame.intersects)) where own.rect.intersects(dirty) {
                NSAttributedString(string: String(own.number), attributes: [.font: Self.font(view.zoom), .foregroundColor: Self.ink]).draw(at: own.rect.origin)
            }
        }
    }
}
