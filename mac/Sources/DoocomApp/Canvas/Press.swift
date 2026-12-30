import AppKit
import DoocomKit

/// 본문의 한 점을 눌렀을 때 그것이 무엇을 누른 것인가. 누르기, 끌기, 커서의 모양이 모두 이것을 따른다.
///
/// 겹치면 위에 적은 것이 이긴다. 새 뜻을 더할 때는 여기에 경우를 더하고 `at`의 차례에 끼운다.
enum Press: Equatable {
    /// 고른 개체의 크기 손잡이. -1, 0, 1은 왼쪽(위)·가운데·오른쪽(아래)이다.
    case size(object: String, x: Int, y: Int)
    /// 고른 개체의 몸통
    case move(object: String)
    /// 고른 개체의 몸통이지만 글자처럼 놓여 끌어서 옮길 수 없다. 누르기는 `move`와 같다.
    case anchored(object: String)
    /// 표의 경계. 끌면 옮기고, 끌지 않으면 보통 누르기다.
    case border(table: String, axis: String, number: Int)
    /// 표의 왼쪽이나 위쪽 바깥 테두리. 표의 자리라 끌어서 바꿀 것이 없다. 한 번 누르면 그 자리의 여백이나 글을 누른 것과 같고, 두 번 누르면 그 표의 속성을 연다. 커서는 글이 아니라 화살표다.
    case edge(table: String, onMargin: Bool)
    /// 바뀐 곳의 번호, 띠, 빨간 선 끝의 `−`. 칸의 번호는 표의 경계에 걸쳐 있어 경계가 먼저다. 누르면 목록에서 그곳이 골라진다. 글을 누르면 늘 커서가 가고, 글 사이의 빨간 세로선도 누를 곳이 아니다.
    case change(id: UInt64)
    /// 본문의 왼쪽 여백. 한 번 누르면 줄, 두 번 누르면 문단을 고르고, 끌면 여러 줄이다.
    case margin
    /// 아직 고르지 않은 개체. 누르기는 `content`와 같고(엔진이 고른다), 커서만 화살표로 다르다.
    case object
    /// 글이나 빈 곳. 엔진이 가장 가까운 글자를 찾는다.
    case content

    /// 표의 선을 잡았는가
    var isLine: Bool { switch self { case .border, .edge: true; default: false } }

    /// 한 번 눌렀을 때의 뜻
    var once: Press {
        switch self {
        case .edge(_, let onMargin): onMargin ? .margin : .content
        case .object: .content
        default: self
        }
    }
}

@MainActor
extension Press {
    /// 경계를 잡은 것으로 보는 거리(화면의 포인트)
    private static let reach: CGFloat = 4

    static func at(_ point: CGPoint, extending: Bool = false, in view: PageView) -> (press: Press, page: Int, rect: CGRect) {
        let (page, own) = view.pagePoint(point)
        let here = view.handles.geometry(page, view)
        let plain: Press = !extending && isMargin(own, on: page, here, in: view) ? .margin : .content
        // 표시는 읽기만 하는 문서에서도 누른다. 다른 파일과 견줄 수 있다.
        let change = extending ? nil : (view.reviewMarks.badge(at: point) ?? view.reviewMarks.hit(at: point)).map { Press.change(id: $0) }
        guard view.isEditable else { return (change ?? plain, page, .zero) }
        if let object = here.objects.first(where: { $0.object == view.handles.selected }) {
            if let (x, y) = view.handles.knob(of: object, at: own, in: view) { return (.size(object: object.object, x: x, y: y), page, object.rect) }
            // 글 뒤에 깔린 것은 그 위의 글을 누르면 글이다.
            if !extending, object.rect.contains(own), !(object.isBehind && view.session.isText(over: object.object, onPage: page, at: own)) { return (view.handles.isAnchored(object.object, in: view) ? .anchored(object: object.object) : .move(object: object.object), page, object.rect) }
        }
        // ⇧누르기는 앞의 선택을 여기까지 늘리려는 것이다.
        if !extending, let (table, press) = border(at: own, in: here, near: reach / view.zoom, onMargin: plain == .margin) { return (press, page, table.rect) }
        if let change { return (change, page, .zero) }
        // 무엇이 골라지는지는 엔진이 정한다. 여기서 네모로 다시 셈하면 겹친 것과 글 뒤에 깔린 것에서 커서와 누른 결과가 어긋난다.
        if !extending, plain == .content, !here.objects.isEmpty, view.session.pickable(onPage: page, at: own) != nil { return (.object, page, .zero) }
        return (plain, page, .zero)
    }

    /// 여백에 놓인 그림과 표는 그것을 누른 것이다. 머리말을 고치는 중에는 본문의 줄을 고를 수 없다.
    private static func isMargin(_ own: CGPoint, on page: Int, _ here: PageGeometry, in view: PageView) -> Bool {
        guard view.repeatedKind == nil, own.x >= 0, let body = view.session.paper(ofPage: page)?.body.rect, own.x < body.minX - 2, body.minY...body.maxY ~= own.y else { return false }
        /// 본문의 절반 넘게 깔린 그림은 바탕이다. 여백에 놓인 작은 그림은 글 뒤에 있어도 누를 수 있다.
        func isGround(_ object: PageGeometry.Object) -> Bool { object.isBehind && object.rect.intersection(body).width > body.width / 2 }
        return !here.objects.contains { !isGround($0) && $0.rect.contains(own) } && !here.tables.contains { $0.rect.contains(own) }
    }

    /// 경계는 글이 없는 틈과 표의 바깥쪽에서만 잡는다. 기본 표는 글과 경계 사이가 1.4pt뿐이라, 가까운 것만으로 정하면 글을 눌러도 경계가 잡힌다.
    private static func border(at own: CGPoint, in here: PageGeometry, near: CGFloat, onMargin: Bool) -> (PageGeometry.Table, Press)? {
        // 표 안의 표가 뒤에 온다. 0번 경계는 표의 자리라 끌어도 칸의 크기가 바뀌지 않는다.
        for table in here.tables.reversed() where table.rect.insetBy(dx: -near, dy: -near).contains(own) {
            let column = table.columns.first { $0.number > 0 && abs($0.at - own.x) <= near }
            let row = table.rows.first { $0.number > 0 && abs($0.at - own.y) <= near }
            let isEdge = column == nil && row == nil && (table.columns.contains { $0.number == 0 && abs($0.at - own.x) <= near } || table.rows.contains { $0.number == 0 && abs($0.at - own.y) <= near })
            guard column != nil || row != nil || isEdge else { continue }
            /// 점이 글 위인가. `slack`은 글의 양 끝에서 글자 사이를 누르려다 벗어나는 만큼이다.
            func isText(_ slack: ClosedRange<CGFloat>) -> Bool {
                here.text.contains { $0.rect.minY <= own.y && own.y <= $0.rect.maxY && $0.width > 0 && $0.rect.minX + slack.lowerBound <= own.x && own.x <= $0.rect.maxX + slack.upperBound }
            }
            // 표 위에 놓인 그림은 그림을 누른 것이다. 표를 품은 글상자와 글 뒤에 깔린 그림은 표의 바탕이다.
            let isObject = here.objects.contains { $0.kind != "table" && !$0.isBehind && !table.table.hasPrefix($0.object + "/") && $0.rect.contains(own) }
            if isObject { return nil }
            // 세로 경계는 글의 바로 옆에 있으므로 벗어난 것을 봐주면, 오른쪽에 맞춘 숫자 옆의 경계를 잡을 수 없다.
            if let column, !isText(0...0) { return (table, .border(table: table.table, axis: "column", number: column.number)) }
            // 왼쪽 테두리도 세로 경계다.
            let isBeside = table.columns.contains { $0.number == 0 && abs($0.at - own.x) <= near }
            // 줄여 보면 잡는 거리가 첫 줄의 빈칸을 다 덮는다. 끌 것이 없는 선이라, 두 번 눌러 속성을 열 만큼 가까울 때만 선이다.
            if isEdge { return isText(isBeside ? 0...0 : -2...6) || !isOnLine(own, of: table, near: near) ? nil : (table, .edge(table: table.table, onMargin: onMargin)) }
            if let row, !isText(-2...6) { return (table, .border(table: table.table, axis: "row", number: row.number)) }
            return nil
        }
        return nil
    }

    /// 두 번 눌러 표의 속성을 열 만큼 선에 가까운가. 끌려고 잡는 거리는 화면의 포인트라, 줄여 보면 작은 칸을 다 덮는다. 칸의 글 옆을 두 번 눌렀는데 창이 뜨지 않게, 그 칸의 크기의 4분의 1까지만 본다.
    static func isOnLine(of address: String, _ point: CGPoint, in view: PageView) -> Bool {
        let (page, own) = view.pagePoint(point)
        guard let table = view.handles.geometry(page, view).tables.first(where: { $0.table == address }) else { return false }
        return isOnLine(own, of: table, near: reach / view.zoom)
    }

    private static func isOnLine(_ own: CGPoint, of table: PageGeometry.Table, near most: CGFloat) -> Bool {
        func isNear(_ value: CGFloat, _ lines: [CGFloat]) -> Bool {
            let sorted = lines.sorted()
            guard let after = sorted.firstIndex(where: { $0 > value }), after > 0 else { return true }
            let (low, high) = (sorted[after - 1], sorted[after])
            let room = (high - low) / 4
            return Swift.min(value - low, high - value) <= Swift.min(most, room)
        }
        let (columns, rows) = (table.columns.map { CGFloat($0.at) }, table.rows.map { CGFloat($0.at) })
        return !table.rect.contains(own) || isNear(own.x, columns) || isNear(own.y, rows)
    }

    var cursor: NSCursor {
        switch self {
        case .border(_, let axis, _): axis == "column" ? .resizeLeftRight : .resizeUpDown
        case .size(_, let x, let y): Self.resizing(x, y)
        case .move: .openHand
        case .anchored, .object, .edge: .arrow
        case .change: .pointingHand
        case .margin: Self.rightArrow
        case .content: .iBeam
        }
    }

    /// 대각선 화살표. `falls`면 왼쪽 위에서 오른쪽 아래로다. macOS 14에는 공개된 대각선 커서가 없어 좌우의 것을 기울인다.
    static func slanted(falls: Bool) -> NSCursor {
        let own = NSCursor.resizeLeftRight.image
        let side = max(own.size.width, own.size.height)
        let image = NSImage(size: NSSize(width: side, height: side), flipped: false) { rect in
            let turn = NSAffineTransform()
            turn.translateX(by: rect.midX, yBy: rect.midY)
            turn.rotate(byDegrees: falls ? -45 : 45)
            turn.concat()
            own.draw(in: CGRect(x: -own.size.width / 2, y: -own.size.height / 2, width: own.size.width, height: own.size.height))
            return true
        }
        return NSCursor(image: image, hotSpot: NSPoint(x: side / 2, y: side / 2))
    }
    private static let (falling, rising) = (slanted(falls: true), slanted(falls: false))

    /// 고른 개체의 손잡이. 틀의 크기를 바꾸는 커서라 가운데에 막대가 없다. 막대가 있는 것은 칸막이를 옮기는 커서이고, 표의 경계가 쓴다.
    private static func resizing(_ x: Int, _ y: Int) -> NSCursor {
        guard #available(macOS 15, *) else { return x == 0 ? .resizeUpDown : y == 0 ? .resizeLeftRight : x == y ? falling : rising }
        let sides: UInt = (y < 0 ? 1 : y > 0 ? 4 : 0) | (x < 0 ? 2 : x > 0 ? 8 : 0)
        return NSCursor.FrameResizePosition(rawValue: sides).map { .frameResize(position: $0, directions: .all) } ?? .arrow
    }

    /// 오른쪽 위를 가리키는 화살표. 여백에서 누르면 오른쪽의 줄이 골라진다는 뜻이다.
    private static let rightArrow: NSCursor = {
        let arrow = NSCursor.arrow
        let size = arrow.image.size
        let flipped = NSImage(size: size, flipped: false) { rect in
            let turn = NSAffineTransform()
            turn.translateX(by: size.width, yBy: 0)
            turn.scaleX(by: -1, yBy: 1)
            turn.concat()
            arrow.image.draw(in: rect)
            return true
        }
        return NSCursor(image: flipped, hotSpot: NSPoint(x: size.width - arrow.hotSpot.x, y: arrow.hotSpot.y))
    }()
}
