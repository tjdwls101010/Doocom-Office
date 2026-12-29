import AppKit
import DesignSystem
import DoocomKit

/// 화면에만 보이는 조판 부호와 투명 선. 배치를 바꾸지 않고, 인쇄와 내보내기와 쪽 목록은 본문의 그림만 쓰므로 거기에는 나오지 않는다.
@MainActor
final class MarksOverlay {
    /// 빈칸, 탭, 줄바꿈, 문단의 끝과 보이지 않는 설정의 자리
    var showsSigns = false
    /// 테두리가 없는 칸과 글상자의 경계
    var showsLines = false
    private var known: [Int: PageMarks] = [:]

    func forget() { known = [:] }

    private func marks(_ page: Int, _ view: PageView) -> PageMarks {
        if let own = known[page] { return own }
        let own = view.session.marks(onPage: page) ?? PageMarks()
        known[page] = own
        return own
    }

    /// 종이는 늘 희므로 화면의 밝기를 따르지 않는다.
    private static let ink = NSColor(srgbRed: 0.16, green: 0.45, blue: 0.86, alpha: 0.75)

    func draw(in view: PageView, _ dirty: CGRect) {
        guard showsSigns || showsLines else { return }
        for page in view.visiblePages {
            let own = marks(page, view)
            // 오른쪽 끝의 딱지가 옆 쪽의 글을 덮지 않게 한다.
            NSGraphicsContext.saveGraphicsState()
            defer { NSGraphicsContext.restoreGraphicsState() }
            if view.isSpread { NSBezierPath(rect: view.pageFrames[page].insetBy(dx: -PageView.gap / 2, dy: -PageView.gap / 2)).addClip() }
            let place = { (x: Double, y: Double, width: Double, height: Double) in view.viewRect(PagePlace(page: page, rect: CGRect(x: x, y: y, width: width, height: height))) }
            if showsLines {
                let path = NSBezierPath()
                for line in own.lines {
                    path.move(to: place(line.x1, line.y1, 0, 0).origin)
                    path.line(to: place(line.x2, line.y2, 0, 0).origin)
                }
                path.lineWidth = 1
                path.setLineDash([3, 2], count: 2, phase: 0)
                Self.ink.withAlphaComponent(0.55).setStroke()
                path.stroke()
            }
            guard showsSigns else { continue }
            Self.ink.setFill()
            Self.ink.setStroke()
            for sign in own.signs {
                let rect = place(sign.x, sign.y, sign.width, sign.height)
                if rect.insetBy(dx: -20, dy: -4).intersects(dirty) { Self.draw(sign.sign, in: rect) }
            }
            var ends: [String: CGFloat] = [:]
            for tag in own.tags {
                let at = place(tag.x, tag.y, 0, 0).origin
                // 한 자리에 여럿이면 나란히 놓는다.
                let left = ends["\(at)"] ?? at.x
                ends["\(at)"] = Self.draw(tag.text, at: CGPoint(x: left, y: at.y)) + 2
            }
        }
    }

    private static func draw(_ sign: PageMarks.Sign.Kind, in rect: CGRect) {
        let middle = rect.minY + rect.height * 0.55
        let path = NSBezierPath()
        path.lineWidth = 1
        switch sign {
        case .space:
            let size = min(max(rect.height * 0.12, 1.5), 3)
            NSBezierPath(ovalIn: CGRect(x: rect.midX - size / 2, y: middle - size / 2, width: size, height: size)).fill()
        case .tab:
            // 너비를 모두 써서 어디까지 미는지 보인다.
            path.move(to: NSPoint(x: rect.minX + 1, y: middle))
            path.line(to: NSPoint(x: rect.maxX - 1, y: middle))
            path.move(to: NSPoint(x: rect.maxX - 4, y: middle - 3))
            path.line(to: NSPoint(x: rect.maxX - 1, y: middle))
            path.line(to: NSPoint(x: rect.maxX - 4, y: middle + 3))
            path.stroke()
        case .lineBreak:
            let x = rect.minX + 5
            path.move(to: NSPoint(x: x, y: middle - 4))
            path.line(to: NSPoint(x: x, y: middle + 4))
            path.move(to: NSPoint(x: x - 3, y: middle + 1))
            path.line(to: NSPoint(x: x, y: middle + 4))
            path.line(to: NSPoint(x: x + 3, y: middle + 1))
            path.stroke()
        case .paragraphEnd:
            let x = rect.minX + 3
            path.move(to: NSPoint(x: x + 7, y: middle - 4))
            path.line(to: NSPoint(x: x + 7, y: middle + 2))
            path.line(to: NSPoint(x: x, y: middle + 2))
            path.move(to: NSPoint(x: x + 3, y: middle - 1))
            path.line(to: NSPoint(x: x, y: middle + 2))
            path.line(to: NSPoint(x: x + 3, y: middle + 5))
            path.stroke()
        }
    }

    /// 줄의 바로 위에 작은 딱지로 적고, 그 오른쪽 끝을 돌려준다.
    private static func draw(_ tag: String, at point: CGPoint) -> CGFloat {
        let text = NSAttributedString(string: tag, attributes: [.font: NSFont.systemFont(ofSize: 8.5, weight: .medium), .foregroundColor: NSColor.white])
        let size = text.size()
        let box = CGRect(x: point.x, y: point.y - size.height + 2, width: size.width + 6, height: size.height)
        ink.setFill()
        NSBezierPath(roundedRect: box, xRadius: 2.5, yRadius: 2.5).fill()
        text.draw(at: CGPoint(x: box.minX + 3, y: box.minY))
        return box.maxX
    }
}
