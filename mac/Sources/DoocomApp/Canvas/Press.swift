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
    /// 본문의 왼쪽 여백. 한 번 누르면 줄, 두 번 누르면 문단을 고르고, 끌면 여러 줄이다.
    case margin
    /// 글이나 고르지 않은 개체나 빈 곳. 엔진이 가장 가까운 글자나 개체를 찾는다.
    case content
}

@MainActor
extension Press {
    /// 경계를 잡은 것으로 보는 거리(화면의 포인트)
    private static let reach: CGFloat = 4

    static func at(_ point: CGPoint, extending: Bool = false, in view: PageView) -> (press: Press, page: Int, rect: CGRect) {
        let (page, own) = view.pagePoint(point)
        let here = view.handles.geometry(page, view)
        let plain: Press = !extending && isMargin(own, on: page, here, in: view) ? .margin : .content
        guard view.isEditable else { return (plain, page, .zero) }
        if let object = here.objects.first(where: { $0.object == view.handles.selected }) {
            if let (x, y) = view.handles.knob(of: object, at: own, in: view) { return (.size(object: object.object, x: x, y: y), page, object.rect) }
            // 글 뒤에 깔린 것은 그 위의 글을 누르면 글이다.
            if !extending, object.rect.contains(own), !(object.isBehind && view.session.isText(over: object.object, onPage: page, at: own)) { return (view.handles.isAnchored(object.object, in: view) ? .anchored(object: object.object) : .move(object: object.object), page, object.rect) }
        }
        // ⇧누르기는 앞의 선택을 여기까지 늘리려는 것이다.
        if !extending, let (table, press) = border(at: own, in: here, near: reach / view.zoom) { return (press, page, table.rect) }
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
    private static func border(at own: CGPoint, in here: PageGeometry, near: CGFloat) -> (PageGeometry.Table, Press)? {
        // 표 안의 표가 뒤에 온다. 0번 경계는 표의 자리라 끌어도 칸의 크기가 바뀌지 않는다.
        for table in here.tables.reversed() where table.rect.insetBy(dx: -near, dy: -near).contains(own) {
            let column = table.columns.first { $0.number > 0 && abs($0.at - own.x) <= near }
            let row = table.rows.first { $0.number > 0 && abs($0.at - own.y) <= near }
            guard column != nil || row != nil else { continue }
            /// 점이 글 위인가. `slack`은 글의 양 끝에서 글자 사이를 누르려다 벗어나는 만큼이다.
            func isText(_ slack: ClosedRange<CGFloat>) -> Bool {
                here.text.contains { $0.rect.minY <= own.y && own.y <= $0.rect.maxY && $0.width > 0 && $0.rect.minX + slack.lowerBound <= own.x && own.x <= $0.rect.maxX + slack.upperBound }
            }
            // 표 위에 놓인 그림은 그림을 누른 것이다. 표를 품은 글상자와 글 뒤에 깔린 그림은 표의 바탕이다.
            let isObject = here.objects.contains { $0.kind != "table" && !$0.isBehind && !table.table.hasPrefix($0.object + "/") && $0.rect.contains(own) }
            if isObject { return nil }
            // 세로 경계는 글의 바로 옆에 있으므로 벗어난 것을 봐주면, 오른쪽에 맞춘 숫자 옆의 경계를 잡을 수 없다.
            if let column, !isText(0...0) { return (table, .border(table: table.table, axis: "column", number: column.number)) }
            if let row, !isText(-2...6) { return (table, .border(table: table.table, axis: "row", number: row.number)) }
            return nil
        }
        return nil
    }

    var cursor: NSCursor {
        switch self {
        case .border(_, let axis, _): axis == "column" ? .resizeLeftRight : .resizeUpDown
        case .size(_, let x, let y): x == 0 ? .resizeUpDown : y == 0 ? .resizeLeftRight : .crosshair
        case .move: .openHand
        case .anchored: .arrow
        case .margin: Self.rightArrow
        case .content: .iBeam
        }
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
