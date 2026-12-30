import AppKit
import DesignSystem
import DoocomKit

/// 본문 위에서 끌어 바꾸는 것: 표의 줄·칸 경계, 고른 개체의 크기와 자리. 무엇을 잡았는지는 `Press`가 정하고, 자리는 엔진의 `geometry`가 준다.
@MainActor
final class CanvasHandles {
    private struct Drag {
        let press: Press
        let page: Int
        let paper: CGSize
        /// 끌기 시작할 때의 자리(쪽 위의 포인트)
        let from: CGPoint
        let given: CGRect
        /// 글자처럼 취급하는 개체면 문단의 정렬. 그런 개체는 자리를 정할 수 없고 글이 놓은 곳에서 커진다.
        let flow: String?
        var rect: CGRect
        var to: CGPoint
        /// 옮기는 개체가 지금 놓일 쪽. `rect`는 이 쪽에서 잰다.
        var over: Int
        /// 끌기로 볼 만큼 움직인 적이 있는가. 손이 떨린 것은 누르기다.
        var hasMoved = false
    }

    /// 이만큼 움직여야 끈 것이다(화면의 포인트). 확대해도 손의 떨림은 같다.
    private static let slop: CGFloat = 3
    private static let reach: CGFloat = 4
    private var known: [Int: PageGeometry] = [:]
    private var drag: Drag?
    /// 고른 개체의 주소. 손잡이는 이것에만 보인다.
    var selected: String? { didSet { if selected != oldValue { (resizable, anchored) = (nil, nil) } } }
    private var resizable: Bool?
    private var anchored: Bool?

    var isDragging: Bool { drag != nil }
    /// 끄는 동안 보이는 네모(쪽 위의 포인트)
    var preview: CGRect? { drag?.rect }
    /// 끌던 개체를 놓을 쪽과 네모
    var landing: (page: Int, rect: CGRect)? { drag.flatMap { if case .move = $0.press, $0.hasMoved { ($0.over, $0.rect) } else { nil } } }
    /// 몸통을 잡고 끄는 개체와 그것이 놓인 자리
    var body: (object: String, page: Int, rect: CGRect)? {
        guard let drag, drag.hasMoved else { return nil }
        return switch drag.press {
        case .move(let object), .anchored(let object): (object, drag.page, drag.given)
        default: nil
        }
    }
    func forget() { (known, resizable, anchored) = ([:], nil, nil) }

    func geometry(_ page: Int, _ view: PageView) -> PageGeometry {
        if let own = known[page] { return own }
        let own = view.session.geometry(ofPage: page) ?? PageGeometry()
        known[page] = own
        return own
    }

    // MARK: 끌기

    /// 잡을 것이면 끌기를 시작하고 참을 준다.
    func begin(_ press: Press, page: Int, rect: CGRect, at point: CGPoint, in view: PageView) -> Bool {
        guard ![.content, .margin, .object].contains(press) else { return false }
        var flow: String?
        if case .size = press, (try? view.session.properties(of: EngineName.objectFormat.rawValue))?["set.as_character"] == true { flow = view.session.formats?.para["alignment"]?.string ?? "justify" }
        let own = view.pagePoint(point).point
        drag = Drag(press: press, page: page, paper: view.session.pageSize(page), from: own, given: rect, flow: flow, rect: rect, to: own, over: page)
        return true
    }

    /// 끌던 것을 버린다. 문서는 바뀌지 않는다.
    func cancel(in view: PageView) {
        drag = nil
        view.setNeedsDisplay(view.visibleRect)
    }

    func drag(to point: CGPoint, isProportional: Bool, in view: PageView) {
        guard var drag else { return }
        let origin = view.pageFrames[drag.page].origin
        drag.to = CGPoint(x: (point.x - origin.x) / view.zoom, y: (point.y - origin.y) / view.zoom)
        let moved = CGSize(width: drag.to.x - drag.from.x, height: drag.to.y - drag.from.y)
        drag.hasMoved = drag.hasMoved || hypot(moved.width, moved.height) * view.zoom > Self.slop
        guard drag.hasMoved else { return self.drag = drag }
        switch drag.press {
        case .size(_, let x, let y):
            drag.rect = ObjectMove.fitted(Self.resized(drag.given, x, y, by: moved, isProportional: isProportional), from: drag.given, on: drag.paper, keepsRatio: x != 0 && y != 0 && isProportional)
            // 놓으면 있게 될 곳을 보인다.
            if let flow = drag.flow {
                let left = flow == "center" ? drag.given.midX - drag.rect.width / 2 : flow == "right" ? drag.given.maxX - drag.rect.width : drag.given.minX
                drag.rect.origin = CGPoint(x: left, y: drag.given.minY)
            }
        case .move:
            // 다른 쪽으로 넘어가면 그 쪽에서 잡은 만큼 떨어진 자리다. 포인터가 있는 쪽이 놓일 쪽이다.
            let (page, own) = view.pagePoint(point)
            drag.over = page
            if page == drag.page { drag.rect = ObjectMove.held(drag.given.offsetBy(dx: moved.width, dy: moved.height), from: drag.given, on: drag.paper) } else {
                let at = CGPoint(x: own.x - (drag.from.x - drag.given.minX), y: own.y - (drag.from.y - drag.given.minY))
                drag.rect = ObjectMove.held(CGRect(origin: at, size: drag.given.size), from: CGRect(origin: .zero, size: drag.given.size), on: view.session.pageSize(page))
            }
        case .border(let table, let axis, let number):
            // 놓을 곳이 보이는 선이므로 선부터 종이 안에 세운다.
            let own = geometry(drag.page, view).tables.first { $0.table == table }
            let whole = axis == "row" ? wholeHeight(table, on: drag.page, view.session) : nil
            let room = ObjectMove.room(forBorder: axis, number, of: own, on: drag.paper, whole: whole)
            if axis == "column" { drag.to.x = min(drag.to.x, drag.from.x + room) } else { drag.to.y = min(drag.to.y, drag.from.y + room) }
        case .content, .margin, .object, .anchored, .edge, .change: break
        }
        self.drag = drag
        view.setNeedsDisplay(view.visibleRect)
    }

    /// 글자처럼 취급하는 표가 통째로 들어가야 하는 본문의 높이. 그런 표는 쪽에서 나뉘지 않아 넘친 줄이 보이지 않는다. 나뉘는 표면 없다.
    private func wholeHeight(_ table: String, on page: Int, _ session: EngineSession) -> CGFloat? {
        guard session.flowsWithText(table), let paper = session.paper(ofPage: page) else { return nil }
        return paper.height - paper.top - paper.bottom - paper.header - paper.footer
    }

    enum Release {
        /// 끌지 않고 누르기만 했다.
        case pressed(Press)
        /// 끌었다. 종이의 끝에 막혀 바뀔 것이 없으면 명령이 없다.
        case dragged(EngineCall?)
    }

    /// 손을 놓으면 한 일을 준다. 잡은 것이 없었으면 `nil`이다. 옮길 수 없으면 까닭을 던진다.
    func end(in view: PageView) throws -> Release? {
        guard let drag else { return nil }
        self.drag = nil
        view.setNeedsDisplay(view.visibleRect)
        let moved = CGSize(width: drag.to.x - drag.from.x, height: drag.to.y - drag.from.y)
        return drag.hasMoved ? .dragged(try call(for: drag, moved, view.session)) : .pressed(drag.press)
    }

    private func call(for drag: Drag, _ moved: CGSize, _ session: EngineSession) throws -> EngineCall? {
        switch drag.press {
        case .border(let table, let axis, let number):
            return EngineCall(.tableMoveBorder, with: ["table": .string(table), "axis": .string(axis), "border": .number(Double(number)), "by": .points(axis == "column" ? moved.width : moved.height)])
        case .size(let object, _, _):
            let size: [String: JSONValue] = ["object": .string(object), "width": .points(drag.rect.width), "height": .points(drag.rect.height)]
            guard drag.flow == nil, let place = ObjectMove.offsets(session, from: drag.given, to: drag.rect) else { return EngineCall(.objectResize, with: size) }
            return EngineCall([.objectResize, .objectFormat]) { _ in [(.objectResize, size), (.objectFormat, ["object": .string(object), "set": place])] }
        case .move(let object) where drag.over != drag.page:
            return EngineCall(.objectMove, with: ["object": .string(object), "page": .number(Double(drag.over + 1)), "x": .points(drag.rect.minX), "y": .points(drag.rect.minY)])
        case .move:
            guard let call = ObjectMove.move(session, from: drag.given, to: drag.rect) else { throw EngineError(reason: ObjectMove.anchored) }
            return ObjectMove.isSame(drag.rect, drag.given) ? nil : call
        case .anchored: throw EngineError(reason: ObjectMove.anchored)
        case .content, .margin, .object, .edge, .change: return nil
        }
    }

    /// 끄는 동안 커서가 보일 모양. 옮길 수 없는 것을 끌고 있으면 되는 것처럼 보이지 않는다.
    var draggingCursor: NSCursor? {
        guard let drag, drag.hasMoved else { return nil }
        if case .anchored = drag.press { return .operationNotAllowed }
        if case .move = drag.press { return .closedHand }
        return drag.press.cursor
    }

    /// 끄는 동안 커서 옆에 보일 값
    func reading(in view: PageView) -> String? {
        guard let drag, drag.hasMoved else { return nil }
        switch drag.press {
        case .size: return "\(Measure.short(drag.rect.width)) × \(Measure.short(drag.rect.height)) mm"
        case .border(let table, let axis, let number):
            // 이 경계가 끝내는 줄이나 칸의 크기. 앞쪽에서 시작한 줄이면 여기서는 알 수 없다.
            guard let own = geometry(drag.page, view).tables.first(where: { $0.table == table }) else { return nil }
            let isColumn = axis == "column"
            guard let start = (isColumn ? own.columns : own.rows).first(where: { $0.number == number - 1 }) else { return nil }
            return "\(isColumn ? "너비" : "높이") \(Measure.short(max(0, (isColumn ? drag.to.x : drag.to.y) - start.at))) mm"
        case .move: return drag.over == drag.page ? nil : "\(drag.over + 1)쪽으로"
        case .anchored, .margin, .object, .content, .edge, .change: return nil
        }
    }

    /// 값을 적은 작은 딱지. 보이는 곳 안에 놓는다. 끄는 중이 아닌 때의 도움말은 `isQuiet`다.
    static func drawReading(_ text: String, beside point: CGPoint, in view: NSView, isQuiet: Bool = false) {
        let own = NSAttributedString(string: text, attributes: [.font: Typeface.digits, .foregroundColor: isQuiet ? Palette.text : Palette.onAccent])
        let size = CGSize(width: own.size().width + 12, height: own.size().height + 6)
        let room = view.visibleRect.insetBy(dx: 4, dy: 4)
        let at = CGPoint(x: max(room.minX, min(point.x + 14, room.maxX - size.width)), y: max(room.minY, min(point.y + 18, room.maxY - size.height)))
        let shape = NSBezierPath(roundedRect: CGRect(origin: at, size: size), xRadius: Radius.control, yRadius: Radius.control)
        (isQuiet ? Palette.panel : Palette.accent).setFill()
        shape.fill()
        if isQuiet { Palette.fieldBorder.setStroke(); shape.stroke() }
        own.draw(at: CGPoint(x: at.x + 6, y: at.y + 3))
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

    /// 고른 개체가 글자처럼 놓여 글과 함께 움직이는가. 그런 것은 끌어서 옮길 수 없다.
    func isAnchored(_ object: String, in view: PageView) -> Bool {
        if let anchored { return anchored }
        let own = view.session.flowsWithText(object)
        anchored = own
        return own
    }

    /// 이 점에서 잡히는 손잡이
    func knob(of object: PageGeometry.Object, at own: CGPoint, in view: PageView) -> (x: Int, y: Int)? {
        knobs(object, in: view).first { Self.isGrabbed(Self.knob(object.rect, $0.x, $0.y), by: own, of: object.rect, view.zoom) }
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
        view.accents.fill.setStroke()
        for page in view.visiblePages {
            for object in geometry(page, view).objects where object.object == selected {
                let rect = drag?.page == page ? drag?.rect ?? object.rect : object.rect
                let frame = view.viewRect(PagePlace(page: drag?.page == page ? drag?.over ?? page : page, rect: rect))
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
        guard let drag, drag.hasMoved else { return }
        defer { reading(in: view).map { Self.drawReading($0, beside: view.viewRect(PagePlace(page: drag.page, rect: CGRect(origin: drag.to, size: .zero))).origin, in: view) } }
        guard case .border(_, let axis, _) = drag.press else { return }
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
    static let fixed = "크기를 변경할 수 없는 개체입니다. 수식의 크기는 글자 크기를 따릅니다"
    static let anchored = "글자처럼 취급하는 개체는 글과 함께 움직입니다. 개체 속성의 배치에서 바꿀 수 있습니다"

    static let atEdge = "용지의 끝이라 더 이동할 수 없습니다"

    /// 글자처럼 취급하는 개체면 `nil`이다.
    static func move(_ session: EngineSession, from: CGRect, to: CGRect) -> EngineCall? {
        offsets(session, from: from, to: to).map { EngineCall(.objectFormat, with: ["set": $0]).named("개체 옮기기") }
    }

    /// 종이를 벗어나지 않게 물린 자리. 벗어나면 보이지도 잡히지도 않는다. 표지의 그림처럼 처음부터 종이에 걸쳐 있던 것은 걸친 만큼까지 그대로 둔다.
    static func held(_ to: CGRect, from: CGRect, on paper: CGSize) -> CGRect {
        func along(_ low: CGFloat, _ length: CGFloat, _ given: ClosedRange<CGFloat>, _ end: CGFloat) -> CGFloat {
            max(min(low, max(end, given.upperBound) - length), min(0, given.lowerBound))
        }
        return CGRect(x: along(to.minX, to.width, from.minX...from.maxX, paper.width), y: along(to.minY, to.height, from.minY...from.maxY, paper.height), width: to.width, height: to.height)
    }

    /// 표의 경계를 오른쪽이나 아래로 얼마까지 끌 수 있는가. 칸 사이의 경계는 표의 너비를 바꾸지 않으므로 맨 끝의 것만 종이에 걸린다. 처음부터 종이를 벗어난 표는 더 벗어나지만 않게 한다.
    static func room(forBorder axis: String, _ number: Int, of table: PageGeometry.Table?, on paper: CGSize, whole: CGFloat?) -> CGFloat {
        guard let table else { return .infinity }
        if axis == "column" { return number == table.columns.map(\.number).max() ? max(0, paper.width - table.rect.maxX) : .infinity }
        if let whole { return max(0, whole - table.rect.height) }
        return max(0, paper.height - (table.rows.first { $0.number == number }?.at ?? table.rect.maxY))
    }

    /// 종이까지만 키운 네모. 끌지 않은 변은 제자리에 있다.
    static func fitted(_ to: CGRect, from: CGRect, on paper: CGSize, keepsRatio: Bool) -> CGRect {
        let room = CGRect(origin: .zero, size: paper).union(from)
        var out = to.intersection(room)
        guard !out.isNull, out != to else { return to }
        if keepsRatio, to.width > 0, to.height > 0 {
            let scale = min(out.width / to.width, out.height / to.height)
            let size = CGSize(width: to.width * scale, height: to.height * scale)
            // 맞은편 모서리는 제자리다.
            out = CGRect(x: to.minX < from.minX ? to.maxX - size.width : to.minX, y: to.minY < from.minY ? to.maxY - size.height : to.minY, width: size.width, height: size.height)
        }
        return out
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

    /// 화살표로 바꾼 크기의 네모. 오른쪽이나 아래에 맞춘 개체는 왼쪽이나 위로 커지고, 가운데에 맞춘 것은 양쪽으로 커진다. 크기를 바꿀 수 없으면 `nil`이다.
    static func resized(_ session: EngineSession, _ from: CGRect, by delta: CGSize) -> CGRect? {
        guard (try? session.properties(of: EngineName.objectResize.rawValue)) != nil else { return nil }
        let now = try? session.properties(of: EngineName.objectFormat.rawValue)
        func side(_ axis: String, _ low: CGFloat, _ length: CGFloat, _ by: CGFloat) -> (CGFloat, CGFloat) {
            // 곧은 선은 그 변이 0이다. 늘리지 않는 변은 그대로 둔다.
            let new = by == 0 ? length : max(min(4, length), length + by)
            let share: CGFloat = switch now?["set.\(axis).align"] { case "end": 1; case "center": 0.5; default: 0 }
            return (low - (new - length) * share, new)
        }
        let ((x, width), (y, height)) = (side("horizontal", from.minX, from.width, delta.width), side("vertical", from.minY, from.height, delta.height))
        return CGRect(x: x, y: y, width: width, height: height)
    }

    /// `from`의 크기를 `to`로. 바꾸지 않은 변은 엔진이 준 그대로 보낸다.
    static func resize(_ session: EngineSession, from: CGRect, to: CGRect) -> EngineCall? {
        guard let now = try? session.properties(of: EngineName.objectResize.rawValue), let width = now["width"], let height = now["height"] else { return nil }
        return EngineCall(.objectResize, with: ["width": to.width == from.width ? width : .points(to.width), "height": to.height == from.height ? height : .points(to.height)])
    }

    /// 화면에서 알아볼 수 없는 차이는 같은 것으로 본다. 자리는 엔진의 정수 단위를 오가며 조금씩 달라진다.
    static func isSame(_ a: CGRect, _ b: CGRect) -> Bool { [a.minX - b.minX, a.minY - b.minY, a.width - b.width, a.height - b.height].allSatisfy { abs($0) < 0.05 } }
}
