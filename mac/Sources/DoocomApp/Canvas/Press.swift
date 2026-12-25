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
    /// 표의 경계. 끌면 옮기고, 끌지 않으면 보통 누르기다.
    case border(table: String, axis: String, number: Int)
    /// 글이나 고르지 않은 개체나 빈 곳. 엔진이 가장 가까운 글자나 개체를 찾는다.
    case content
}

@MainActor
extension Press {
    /// 경계를 잡은 것으로 보는 거리(화면의 포인트)
    private static let reach: CGFloat = 4

    static func at(_ point: CGPoint, extending: Bool = false, in view: PageView) -> (press: Press, page: Int, rect: CGRect) {
        let (page, own) = view.pagePoint(point)
        guard view.isEditable else { return (.content, page, .zero) }
        let here = view.handles.geometry(page, view)
        if let object = here.objects.first(where: { $0.object == view.handles.selected }) {
            if let (x, y) = view.handles.knob(of: object, at: own, in: view) { return (.size(object: object.object, x: x, y: y), page, object.rect) }
            if object.rect.contains(own) { return (.move(object: object.object), page, object.rect) }
        }
        // ⇧누르기는 앞의 선택을 여기까지 늘리려는 것이다.
        if !extending, let (table, press) = border(at: own, in: here, near: reach / view.zoom) { return (press, page, table.rect) }
        return (.content, page, .zero)
    }

    /// 경계는 글이 없는 틈과 표의 바깥쪽에서만 잡는다. 기본 표는 글과 경계 사이가 1.4pt뿐이라, 가까운 것만으로 정하면 글을 눌러도 경계가 잡힌다.
    private static func border(at own: CGPoint, in here: PageGeometry, near: CGFloat) -> (PageGeometry.Table, Press)? {
        // 표 안의 표가 뒤에 온다. 0번 경계는 표의 자리라 끌어도 칸의 크기가 바뀌지 않는다.
        for table in here.tables.reversed() where table.rect.insetBy(dx: -near, dy: -near).contains(own) {
            let column = table.columns.first { $0.number > 0 && abs($0.at - own.x) <= near }
            let row = table.rows.first { $0.number > 0 && abs($0.at - own.y) <= near }
            guard column != nil || row != nil else { continue }
            // 글의 양 끝에서는 글자 사이를 누르려다 조금 벗어나기 쉽다.
            let isText = here.text.contains { $0.rect.minY <= own.y && own.y <= $0.rect.maxY && $0.width > 0 && $0.rect.minX - 2 <= own.x && own.x <= $0.rect.maxX + 6 }
            // 칸에 놓인 그림은 그림을 누른 것이다.
            let isObject = here.objects.contains { $0.kind != "table" && $0.object.hasPrefix(table.table + "/") && $0.rect.contains(own) }
            if isText || isObject { return nil }
            if let column { return (table, .border(table: table.table, axis: "column", number: column.number)) }
            if let row { return (table, .border(table: table.table, axis: "row", number: row.number)) }
        }
        return nil
    }

    var cursor: NSCursor {
        switch self {
        case .border(_, let axis, _): axis == "column" ? .resizeLeftRight : .resizeUpDown
        case .size(_, let x, let y): x == 0 ? .resizeUpDown : y == 0 ? .resizeLeftRight : .crosshair
        case .move: .openHand
        case .content: .iBeam
        }
    }
}
