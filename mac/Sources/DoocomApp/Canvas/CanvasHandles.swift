import AppKit
import DesignSystem
import DoocomKit

/// 본문 위에서 끌어 바꾸는 것: 표의 줄·칸 경계, 고른 개체의 크기와 자리. 자리는 엔진의 `geometry`가 준다.
@MainActor
final class CanvasHandles {
    enum Grip: Equatable {
        case border(table: String, axis: String, number: Int)
        /// 개체의 여덟 손잡이. -1, 0, 1은 왼쪽(위)·가운데·오른쪽(아래)이다.
        case size(object: String, x: Int, y: Int)
        case move(object: String)
    }

    private struct Drag {
        let grip: Grip
        let page: Int
        /// 끌기 시작할 때의 자리(쪽 위의 포인트)
        let from: CGPoint
        let given: CGRect
        /// 글자처럼 취급하는 개체면 문단의 정렬. 그런 개체는 자리를 정할 수 없고 글이 놓은 곳에서 커진다.
        let flow: String?
        var rect: CGRect
        var to: CGPoint
        /// 거의 움직이지 않았으면 끈 것으로 보지 않는다.
        var hasMoved: Bool { abs(to.x - from.x) + abs(to.y - from.y) > 1 }
    }

    private static let reach: CGFloat = 4
    private var known: [Int: PageGeometry] = [:]
    private var drag: Drag?
    /// 고른 개체의 주소. 손잡이는 이것에만 보인다.
    var selected: String? { didSet { if selected != oldValue { resizable = nil } } }
    private var resizable: Bool?

    var isDragging: Bool { drag != nil }
    /// 끄는 동안 보이는 네모(쪽 위의 포인트)
    var preview: CGRect? { drag?.rect }
    /// 개체를 잡았지만 끌지 않았는가
    var isStill: Bool {
        guard let drag, case .move = drag.grip else { return false }
        return !drag.hasMoved
    }
    func forget() { (known, resizable) = ([:], nil) }

    func geometry(_ page: Int, _ view: PageView) -> PageGeometry {
        if let own = known[page] { return own }
        let own = view.session.geometry(ofPage: page) ?? PageGeometry()
        known[page] = own
        return own
    }

    // MARK: 잡기

    private func grip(at point: CGPoint, in view: PageView) -> (grip: Grip, page: Int, rect: CGRect)? {
        guard view.isEditable else { return nil }
        let (page, own) = view.pagePoint(point)
        let near = Self.reach / view.zoom
        let here = geometry(page, view)
        if let object = here.objects.first(where: { $0.object == selected }) {
            for (x, y) in knobs(object, in: view) where Self.isGrabbed(Self.knob(object.rect, x, y), by: own, of: object.rect, view.zoom) {
                return (.size(object: object.object, x: x, y: y), page, object.rect)
            }
            if object.rect.contains(own) { return (.move(object: object.object), page, object.rect) }
        }
        // 표 안의 표가 뒤에 온다. 0번 경계는 표의 자리라 끌어도 칸의 크기가 바뀌지 않는다.
        for table in here.tables.reversed() where table.rect.insetBy(dx: -near, dy: -near).contains(own) {
            if let border = table.columns.first(where: { $0.number > 0 && abs($0.at - own.x) <= near }) { return (.border(table: table.table, axis: "column", number: border.number), page, table.rect) }
            if let border = table.rows.first(where: { $0.number > 0 && abs($0.at - own.y) <= near }) { return (.border(table: table.table, axis: "row", number: border.number), page, table.rect) }
        }
        return nil
    }

    func cursor(at point: CGPoint, in view: PageView) -> NSCursor? {
        switch grip(at: point, in: view)?.grip {
        case .border(_, let axis, _): axis == "column" ? .resizeLeftRight : .resizeUpDown
        case .size(_, let x, let y): x == 0 ? .resizeUpDown : y == 0 ? .resizeLeftRight : .crosshair
        case .move: .openHand
        case nil: nil
        }
    }

    func begin(at point: CGPoint, in view: PageView) -> Bool {
        guard let (grip, page, rect) = grip(at: point, in: view) else { return false }
        let own = view.pagePoint(point).point
        var flow: String?
        if case .size = grip, (try? view.session.properties(of: EngineName.objectFormat.rawValue))?["set.as_character"] == true { flow = view.session.formats?.para["alignment"]?.string ?? "justify" }
        drag = Drag(grip: grip, page: page, from: own, given: rect, flow: flow, rect: rect, to: own)
        return true
    }

    func drag(to point: CGPoint, isProportional: Bool, in view: PageView) {
        guard var drag else { return }
        let origin = view.pageFrames[drag.page].origin
        drag.to = CGPoint(x: (point.x - origin.x) / view.zoom, y: (point.y - origin.y) / view.zoom)
        let moved = CGSize(width: drag.to.x - drag.from.x, height: drag.to.y - drag.from.y)
        switch drag.grip {
        case .size(_, let x, let y):
            drag.rect = Self.resized(drag.given, x, y, by: moved, isProportional: isProportional)
            // 놓으면 있게 될 곳을 보인다.
            if let flow = drag.flow {
                let left = flow == "center" ? drag.given.midX - drag.rect.width / 2 : flow == "right" ? drag.given.maxX - drag.rect.width : drag.given.minX
                drag.rect.origin = CGPoint(x: left, y: drag.given.minY)
            }
        case .move: drag.rect = drag.given.offsetBy(dx: moved.width, dy: moved.height)
        case .border: break
        }
        self.drag = drag
        view.setNeedsDisplay(view.visibleRect)
    }

    /// 손을 놓으면 바꿀 명령을 준다. 거의 움직이지 않았으면 아무것도 하지 않는다. 옮길 수 없으면 까닭을 던진다.
    func end(in view: PageView) throws -> EngineCall? {
        guard let drag else { return nil }
        self.drag = nil
        view.setNeedsDisplay(view.visibleRect)
        let moved = CGSize(width: drag.to.x - drag.from.x, height: drag.to.y - drag.from.y)
        guard drag.hasMoved else { return nil }
        switch drag.grip {
        case .border(let table, let axis, let number):
            return EngineCall(.tableMoveBorder, with: ["table": .string(table), "axis": .string(axis), "border": .number(Double(number)), "by": .points(axis == "column" ? moved.width : moved.height)])
        case .size(let object, _, _):
            let size: [String: JSONValue] = ["object": .string(object), "width": .points(drag.rect.width), "height": .points(drag.rect.height)]
            guard drag.flow == nil, let place = ObjectMove.offsets(view.session, from: drag.given, to: drag.rect) else { return EngineCall(.objectResize, with: size) }
            return EngineCall([.objectResize, .objectFormat]) { _ in [(.objectResize, size), (.objectFormat, ["object": .string(object), "set": place])] }
        case .move:
            guard let call = ObjectMove.move(view.session, by: moved) else { throw EngineError(reason: ObjectMove.anchored) }
            return call
        }
    }

    // MARK: 크기 손잡이

    /// 고른 개체에 보일 손잡이. 고칠 수 없는 문서와 크기를 바꿀 수 없는 개체(수식, 크기를 비율로 정한 것)에는 없고, 작은 개체에서는 그림을 덮지 않게 줄인다.
    func knobs(_ object: PageGeometry.Object, in view: PageView) -> [(x: Int, y: Int)] {
        guard view.isEditable, canResize(in: view) else { return [] }
        let (width, height) = (object.width * view.zoom, object.height * view.zoom)
        if max(width, height) < Self.tiny { return [(1, 1)] }
        // 납작한 것은 위아래의 손잡이가 겹치므로 맞은편 두 모서리만 둔다.
        if min(width, height) < Self.tiny { return [(-1, -1), (1, 1)] }
        return Self.corners.filter { ($0.0 != 0 || width >= Self.roomy) && ($0.1 != 0 || height >= Self.roomy) }.map { ($0.0, $0.1) }
    }

    /// 손잡이의 지름은 8포인트다. 한 변이 이보다 짧으면 두 모서리의 손잡이가 붙고(`tiny`), 셋이 나란하면 사이가 없다(`roomy`).
    private static let (tiny, roomy): (CGFloat, CGFloat) = (16, 40)

    /// 고른 개체의 크기를 엔진이 바꿀 수 있는가. 고른 것이 바뀔 때만 다시 묻는다.
    private func canResize(in view: PageView) -> Bool {
        if let resizable { return resizable }
        let own = (try? view.session.properties(of: EngineName.objectResize.rawValue)) != nil
        resizable = own
        return own
    }

    /// 손잡이를 잡은 것으로 볼 만큼 가까운가. 작은 개체의 안쪽은 잡아 옮길 자리를 남긴다.
    private static func isGrabbed(_ knob: CGPoint, by point: CGPoint, of rect: CGRect, _ zoom: CGFloat) -> Bool {
        let distance = hypot(point.x - knob.x, point.y - knob.y) * zoom
        let inside = min(rect.width, rect.height) * zoom / 4
        return distance <= (rect.contains(point) ? min(reach * 2, max(inside, 2)) : reach * 2)
    }

    private static let corners = [(-1, -1), (1, -1), (-1, 1), (1, 1), (0, -1), (0, 1), (-1, 0), (1, 0)]

    private static func knob(_ rect: CGRect, _ x: Int, _ y: Int) -> CGPoint {
        CGPoint(x: rect.midX + CGFloat(x) * rect.width / 2, y: rect.midY + CGFloat(y) * rect.height / 2)
    }

    /// 한 변의 새 길이. 끌지 않은 변은 그대로다. 곧은 선은 너비나 높이가 0이고, 손이 떨린 것보다 많이 끌어야 기운다.
    private static func side(_ now: CGFloat, _ way: Int, by delta: CGFloat) -> CGFloat {
        let moved = CGFloat(way) * delta
        if way == 0 { return now }
        return now > 0 ? max(min(4, now), now + moved) : moved < 4 ? 0 : moved
    }

    /// 모서리를 끌면 가로세로 비를 지킨다. 맞은편은 제자리에 있다.
    static func resized(_ rect: CGRect, _ x: Int, _ y: Int, by delta: CGSize, isProportional: Bool) -> CGRect {
        var size = CGSize(width: side(rect.width, x, by: delta.width), height: side(rect.height, y, by: delta.height))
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
            for object in geometry(page, view).objects where object.object == selected {
                let rect = drag?.page == page ? drag?.rect ?? object.rect : object.rect
                let frame = view.viewRect(PagePlace(page: page, rect: rect))
                let outline = NSBezierPath(rect: frame)
                outline.lineWidth = 1
                outline.stroke()
                for (x, y) in knobs(object, in: view) {
                    let at = Self.knob(frame, x, y)
                    let dot = NSBezierPath(ovalIn: CGRect(x: at.x - 4, y: at.y - 4, width: 8, height: 8))
                    NSColor.white.setFill()
                    dot.fill()
                    dot.lineWidth = 1.5
                    dot.stroke()
                }
            }
        }
        guard let drag, case .border(_, let axis, _) = drag.grip else { return }
        // 끄는 동안의 안내선
        let guide = NSBezierPath()
        let rect = view.viewRect(PagePlace(page: drag.page, rect: drag.rect))
        let to = view.viewRect(PagePlace(page: drag.page, rect: CGRect(origin: drag.to, size: .zero))).origin
        if axis == "column" { guide.move(to: NSPoint(x: to.x, y: rect.minY)); guide.line(to: NSPoint(x: to.x, y: rect.maxY)) } else { guide.move(to: NSPoint(x: rect.minX, y: to.y)); guide.line(to: NSPoint(x: rect.maxX, y: to.y)) }
        guide.lineWidth = 1.5
        guide.stroke()
    }
}

extension PageGeometry.Table {
    var rect: CGRect {
        guard let left = columns.first, let right = columns.last, let top = rows.first, let bottom = rows.last else { return .zero }
        return CGRect(x: left.at, y: top.at, width: right.at - left.at, height: bottom.at - top.at)
    }

    func contains(_ point: CGPoint) -> Bool { rect.contains(point) }
}

/// 고른 개체의 자리와 크기를 조금 바꾸는 명령. 끌 때와 화살표가 함께 쓴다.
@MainActor
enum ObjectMove {
    static let fixed = "크기를 바꿀 수 없는 개체입니다. 수식의 크기는 글자 크기를 바꾸면 함께 바뀝니다"
    static let anchored = "글자처럼 취급하는 개체는 글과 함께 움직입니다. 개체 속성의 배치에서 바꿀 수 있습니다"

    /// 글자처럼 취급하는 개체면 `nil`이다.
    static func move(_ session: EngineSession, by delta: CGSize) -> EngineCall? {
        offsets(session, from: .zero, to: CGRect(origin: CGPoint(x: delta.width, y: delta.height), size: .zero)).map { EngineCall(.objectFormat, with: ["set": $0]) }
    }

    /// 개체가 `from`에서 `to`로 가게 하는 `object.format`의 `set`. 크기는 이미 `to`라고 본다. 글자처럼 취급하는 개체면 `nil`이다.
    ///
    /// 성진: 안쪽과 바깥쪽에 맞춘 개체는 쪽마다 기준이 바뀌는데 왼쪽에 맞춘 것으로 센다, 그런 개체를 끌어 어긋난다는 말이 있으면 쪽 번호로 가른다.
    static func offsets(_ session: EngineSession, from: CGRect, to: CGRect) -> JSONValue? {
        guard let now = try? session.properties(of: EngineName.objectFormat.rawValue), now["set.as_character"] == false else { return nil }
        // 거리는 맞춘 쪽에서 잰다. 오른쪽이나 아래에 맞춘 것은 그쪽 끝에서 안으로 잰 것이다.
        func offset(_ axis: String, _ start: CGFloat, _ middle: CGFloat, _ end: CGFloat) -> JSONValue {
            let by = switch now["set.\(axis).align"] { case "end": -end; case "center": middle; default: start }
            return ["offset": .points((now["set.\(axis).offset"]?.length(in: .point) ?? 0) + by)]
        }
        return ["horizontal": offset("horizontal", to.minX - from.minX, to.midX - from.midX, to.maxX - from.maxX), "vertical": offset("vertical", to.minY - from.minY, to.midY - from.midY, to.maxY - from.maxY)]
    }

    static func resize(_ session: EngineSession, by delta: CGSize) -> EngineCall? {
        guard let now = try? session.properties(of: EngineName.objectResize.rawValue), let width = now["width"]?.length(in: .point), let height = now["height"]?.length(in: .point) else { return nil }
        // 늘리지 않는 변은 엔진이 준 그대로 보낸다. 곧은 선은 그 변이 0이다.
        func side(_ now: Double, _ by: CGFloat) -> JSONValue { .points(by == 0 ? now : max(min(4, now), now + by)) }
        return EngineCall(.objectResize, with: ["width": side(width, delta.width), "height": side(height, delta.height)])
    }
}
