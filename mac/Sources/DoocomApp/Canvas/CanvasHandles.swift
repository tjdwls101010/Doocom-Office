import AppKit
import DesignSystem
import DoocomKit

/// 본문 위에서 끌어 바꾸는 것: 표의 칸 경계와 그림의 크기. 자리는 엔진의 `geometry`가 준다.
@MainActor
final class CanvasHandles {
    enum Grip: Equatable {
        case column(table: String, index: Int)
        case row(table: String, index: Int)
        /// 그림의 여덟 손잡이. -1, 0, 1은 왼쪽(위)·가운데·오른쪽(아래)이다.
        case object(at: String, x: Int, y: Int)
    }

    private struct Drag {
        let grip: Grip
        let page: Int
        /// 끌기 시작할 때의 자리(쪽 위의 포인트)
        let from: CGPoint
        var rect: CGRect
        var to: CGPoint
    }

    private static let reach: CGFloat = 4
    private var geometry: [Int: PageGeometry] = [:]
    private var drag: Drag?
    /// 엔진 대신 자리를 주는 것. 시험이 바꾼다.
    var source: ((Int) -> PageGeometry?)?
    /// 고른 그림의 주소. 손잡이는 이것에만 보인다.
    var selected: String?

    var isDragging: Bool { drag != nil }
    func forget() { geometry = [:] }

    private func geometry(_ page: Int, _ view: PageView) -> PageGeometry {
        if let own = geometry[page] { return own }
        let own = (source.map { $0(page) } ?? view.session.geometry(ofPage: page)) ?? PageGeometry()
        geometry[page] = own
        return own
    }

    // MARK: 잡기

    func grip(at point: CGPoint, in view: PageView) -> (grip: Grip, page: Int, rect: CGRect)? {
        let (page, own) = view.pagePoint(point)
        let near = Self.reach / view.zoom
        let here = geometry(page, view)
        for object in here.objects where object.at == selected {
            for (x, y) in Self.corners where hypot(own.x - Self.knob(object.rect, x, y).x, own.y - Self.knob(object.rect, x, y).y) <= near * 2 {
                return (.object(at: object.at, x: x, y: y), page, object.rect)
            }
        }
        for table in here.tables {
            guard let left = table.columns.first, let right = table.columns.last, let top = table.rows.first, let bottom = table.rows.last else { continue }
            let rect = CGRect(x: left, y: top, width: right - left, height: bottom - top)
            guard rect.insetBy(dx: -near, dy: -near).contains(own) else { continue }
            // 왼쪽 끝과 위쪽 끝은 표의 자리라 끌어도 칸의 크기가 바뀌지 않는다.
            if let index = table.columns.indices.dropFirst().first(where: { abs(table.columns[$0] - own.x) <= near }) { return (.column(table: table.at, index: index), page, rect) }
            if let index = table.rows.indices.dropFirst().first(where: { abs(table.rows[$0] - own.y) <= near }) { return (.row(table: table.at, index: index), page, rect) }
        }
        return nil
    }

    func cursor(at point: CGPoint, in view: PageView) -> NSCursor? {
        switch grip(at: point, in: view)?.grip {
        case .column: .resizeLeftRight
        case .row: .resizeUpDown
        case .object(_, let x, let y): x == 0 ? .resizeUpDown : y == 0 ? .resizeLeftRight : .crosshair
        case nil: nil
        }
    }

    func begin(at point: CGPoint, in view: PageView) -> Bool {
        guard let (grip, page, rect) = grip(at: point, in: view) else { return false }
        let own = view.pagePoint(point).point
        drag = Drag(grip: grip, page: page, from: own, rect: rect, to: own)
        return true
    }

    func drag(to point: CGPoint, isProportional: Bool, in view: PageView) {
        guard var drag else { return }
        let origin = view.pageFrames[drag.page].origin
        drag.to = CGPoint(x: (point.x - origin.x) / view.zoom, y: (point.y - origin.y) / view.zoom)
        if case .object(let at, let x, let y) = drag.grip, let object = geometry(drag.page, view).objects.first(where: { $0.at == at }) {
            drag.rect = Self.resized(object.rect, x, y, by: CGSize(width: drag.to.x - drag.from.x, height: drag.to.y - drag.from.y), isProportional: isProportional)
        }
        self.drag = drag
        view.setNeedsDisplay(view.visibleRect)
    }

    /// 손을 놓으면 바꿀 명령을 준다. 거의 움직이지 않았으면 아무것도 하지 않는다.
    func end(in view: PageView) -> EngineCall? {
        guard let drag else { return nil }
        self.drag = nil
        view.setNeedsDisplay(view.visibleRect)
        let moved = CGSize(width: drag.to.x - drag.from.x, height: drag.to.y - drag.from.y)
        guard abs(moved.width) + abs(moved.height) > 1 else { return nil }
        let millimeters = { (points: CGFloat) in JSONValue.number((Double(points) / 72 * 25.4 * 100).rounded() / 100) }
        switch drag.grip {
        case .column(let table, let index):
            return EngineCall(.tableMoveBorder, on: .document, with: ["at": .string(table), "what": "column", "index": .number(Double(index)), "by_mm": millimeters(moved.width)])
        case .row(let table, let index):
            return EngineCall(.tableMoveBorder, on: .document, with: ["at": .string(table), "what": "row", "index": .number(Double(index)), "by_mm": millimeters(moved.height)])
        case .object(let at, _, _):
            let size = drag.rect.size
            return EngineCall(.objectResize, on: .document, with: ["at": .string(at), "width_mm": millimeters(size.width), "height_mm": millimeters(size.height)])
        }
    }

    // MARK: 그림의 손잡이

    private static let corners = [(-1, -1), (1, -1), (-1, 1), (1, 1), (0, -1), (0, 1), (-1, 0), (1, 0)]

    private static func knob(_ rect: CGRect, _ x: Int, _ y: Int) -> CGPoint {
        CGPoint(x: rect.midX + CGFloat(x) * rect.width / 2, y: rect.midY + CGFloat(y) * rect.height / 2)
    }

    /// 모서리를 끌면 가로세로 비를 지킨다. 맞은편은 제자리에 있다.
    static func resized(_ rect: CGRect, _ x: Int, _ y: Int, by delta: CGSize, isProportional: Bool) -> CGRect {
        var size = CGSize(width: max(4, rect.width + CGFloat(x) * delta.width), height: max(4, rect.height + CGFloat(y) * delta.height))
        if x != 0, y != 0, isProportional, rect.width > 0, rect.height > 0 {
            let scale = max(size.width / rect.width, size.height / rect.height)
            size = CGSize(width: rect.width * scale, height: rect.height * scale)
        }
        return CGRect(x: x < 0 ? rect.maxX - size.width : rect.minX, y: y < 0 ? rect.maxY - size.height : rect.minY, width: size.width, height: size.height)
    }

    // MARK: 그리기

    func draw(in view: PageView) {
        Palette.accent.setStroke()
        for page in view.visiblePages {
            for object in geometry(page, view).objects where object.at == selected {
                let rect = drag?.page == page ? drag?.rect ?? object.rect : object.rect
                let frame = view.viewRect(PagePlace(page: page, rect: rect))
                let outline = NSBezierPath(rect: frame)
                outline.lineWidth = 1
                outline.stroke()
                for (x, y) in Self.corners {
                    let at = Self.knob(frame, x, y)
                    let dot = NSBezierPath(ovalIn: CGRect(x: at.x - 4, y: at.y - 4, width: 8, height: 8))
                    NSColor.white.setFill()
                    dot.fill()
                    dot.lineWidth = 1.5
                    dot.stroke()
                }
            }
        }
        guard let drag else { return }
        // 끄는 동안의 안내선
        let guide = NSBezierPath()
        let rect = view.viewRect(PagePlace(page: drag.page, rect: drag.rect))
        let to = view.viewRect(PagePlace(page: drag.page, rect: CGRect(origin: drag.to, size: .zero))).origin
        switch drag.grip {
        case .column: guide.move(to: NSPoint(x: to.x, y: rect.minY)); guide.line(to: NSPoint(x: to.x, y: rect.maxY))
        case .row: guide.move(to: NSPoint(x: rect.minX, y: to.y)); guide.line(to: NSPoint(x: rect.maxX, y: to.y))
        case .object: return
        }
        guide.lineWidth = 1.5
        guide.stroke()
    }
}
