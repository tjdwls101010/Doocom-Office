import AppKit
import DesignSystem
import DoocomKit

/// 테두리를 그림에서 눌러 정한다. 고른 종류·굵기·색은 켜져 있는 변에 바로 입히고, 꺼진 변은 누르면 그 선으로 켜진다.
@MainActor
final class BorderEditor: NSStackView {
    /// 이름은 `cell.border`의 `edges`와 같다.
    enum Side: String, CaseIterable {
        case left, right, top, bottom
        case vertical = "inside_vertical"
        case horizontal = "inside_horizontal"
        case diagonalDown = "diagonal_down"
        case diagonalUp = "diagonal_up"

        var name: String {
            switch self {
            case .left: "왼쪽"
            case .right: "오른쪽"
            case .top: "위"
            case .bottom: "아래"
            case .vertical: "안쪽 세로"
            case .horizontal: "안쪽 가로"
            case .diagonalDown: "대각선 ＼"
            case .diagonalUp: "대각선 ／"
            }
        }
    }

    private let scope: FormScope
    /// 변의 지금 선. 묶음이거나 `"none"`이고, 섞였으면 `nil`이다.
    private let current: (Side) -> JSONValue?
    private let draw: (Side, JSONValue) -> Void
    /// 선이 서로 다르지만 어디에나 있는 변인가
    private let isDrawn: (Side) -> Bool
    private let sides: [Side]
    private var pen: [String: JSONValue] = ["kind": "solid", "width": "0.12mm", "color": "#000000"]
    private var changesDrawn = true

    init(_ scope: FormScope, _ sides: [Side], fill: String, line current: @escaping (Side) -> JSONValue?, draw: @escaping (Side, JSONValue) -> Void, isDrawn: @escaping (Side) -> Bool = { _ in false }) {
        (self.scope, self.sides, self.current, self.draw, self.isDrawn) = (scope, sides, current, draw, isDrawn)
        let inner = sides.count > 4
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.horizontal, .top, Space.huge)
        // 지금 선으로 연다. 변마다 다르면 앞의 변의 것이다.
        if let own = sides.lazy.compactMap({ current($0)?.object }).first { pen.merge(own) { $1 } }

        let kind = ChoiceField("선 종류", Dialogs.lineKinds.map { .init($0.0, $0.1) }) { [weak self] in self?.take("kind", $0) }
        kind.show(pen["kind"]?.string)
        let width = ChoiceField("굵기", Dialogs.lineWidths.map { .init("\($0)mm", "\($0) mm") }) { [weak self] in self?.take("width", $0) }
        width.show(pen["width"]?.string)
        let color = ColorField("선 색") { [weak self] in self?.take("color", $0) }
        color.show(pen["color"]?.string)
        let changes = CheckBox("켜진 변에 바로 적용") { [weak self] in self?.changesDrawn = $0 }
        changes.show(true)
        let line = { (name: String, control: NSView) in row([Label(name, Typeface.body, Palette.secondaryText).fixed(width: 30), control]) }
        let presets = row([preset("없음", []), preset("바깥쪽", [.left, .right, .top, .bottom])] + (inner ? [preset("모두", [.left, .right, .top, .bottom, .vertical, .horizontal])] : []), spacing: Space.tiny)
        let toggles = PickSides(sides) { [weak self] in self?.toggle($0) } isOn: { current($0).map { $0 != "none" } }
        scope.model.watch { [weak toggles] in toggles?.refresh() }
        addArrangedSubview(column([line("종류", kind), line("굵기", width), line("색", color), changes, presets], spacing: Space.small))
        let picture = BorderPicture(model: scope.model, sides: sides, fill: { NSColor(hex: scope.string(fill)) }, line: { current($0)?.object }) { [weak self] in self?.toggle($0) }
        addArrangedSubview(row([picture, toggles], spacing: Space.medium, align: .top))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private func preset(_ title: String, _ on: [Side]) -> ToolButton {
        let own = ToolButton(title, icon: nil, look: .menu) { [weak self] _ in
            guard let self else { return }
            for side in self.sides where !side.isDiagonal || on.isEmpty { self.draw(side, on.contains(side) ? .object(self.pen) : "none") }
        }
        own.takesFocus = true
        return own
    }

    /// 지금 펜과 같은 선이면 지우고, 아니면 그 선으로 바꾼다.
    private func toggle(_ side: Side) {
        guard !sameAsPen(side) else { return draw(side, "none") }
        draw(side, .object(pen))
        // 칸 하나의 두 대각선은 선 하나를 함께 쓴다.
        if side.isDiagonal { for other in sides where other.isDiagonal && other != side && hasLine(other) { draw(other, .object(pen)) } }
    }

    private func hasLine(_ side: Side) -> Bool { current(side).map { $0.object != nil } ?? isDrawn(side) }

    /// 펜을 바꾸고, 켜진 변의 선도 그 한 가지만 바꾼다. 나머지는 변마다 있던 대로다.
    private func take(_ key: String, _ value: String) {
        pen[key] = .string(value)
        guard changesDrawn else { return }
        for side in sides where hasLine(side) { draw(side, .object((current(side)?.object ?? [:]).merging([key: .string(value)]) { $1 })) }
    }
}

extension BorderEditor {
    /// 엔진은 색을 대문자로 답한다.
    private func sameAsPen(_ side: Side) -> Bool {
        guard let own = current(side)?.object else { return false }
        return own["kind"] == pen["kind"] && own["width"] == pen["width"] && own["color"]?.string?.lowercased() == pen["color"]?.string?.lowercased()
    }
}

extension BorderEditor.Side {
    var isDiagonal: Bool { self == .diagonalDown || self == .diagonalUp }
}

/// 변의 이름으로 켜고 끄는 단추들. 그림을 누르기 어려운 사람도 같은 일을 할 수 있다.
@MainActor
private final class PickSides: NSStackView {
    private var buttons: [(BorderEditor.Side, CheckBox)] = []
    /// 섞였으면 `nil`이다.
    private let isOn: (BorderEditor.Side) -> Bool?

    init(_ sides: [BorderEditor.Side], toggle: @escaping (BorderEditor.Side) -> Void, isOn: @escaping (BorderEditor.Side) -> Bool?) {
        self.isOn = isOn
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.vertical, .leading, 3)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("선을 그을 변")
        for side in sides {
            let own = CheckBox(side.name) { _ in toggle(side) }
            buttons.append((side, own))
            addArrangedSubview(own)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func refresh() { for (side, button) in buttons { button.show(isOn(side)) } }
}

@MainActor
private final class BorderPicture: NSView {
    private let sides: [BorderEditor.Side]
    private let fill: () -> NSColor?
    private let line: (BorderEditor.Side) -> [String: JSONValue]?
    private let toggle: (BorderEditor.Side) -> Void

    init(
        model: FormModel, sides: [BorderEditor.Side], fill: @escaping () -> NSColor?, line: @escaping (BorderEditor.Side) -> [String: JSONValue]?, toggle: @escaping (BorderEditor.Side) -> Void
    ) {
        (self.sides, self.fill, self.line, self.toggle) = (sides, fill, line, toggle)
        super.init(frame: .zero)
        fixed(width: 124, height: 124)
        model.watch { [weak self] in self?.needsDisplay = true }
        toolTip = "변이나 대각선을 누르면 선이 켜지고 꺼집니다"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    private var box: CGRect { bounds.insetBy(dx: 14, dy: 14) }

    private func ends(_ side: BorderEditor.Side) -> (NSPoint, NSPoint) {
        let b = box
        return switch side {
        case .left: (NSPoint(x: b.minX, y: b.minY), NSPoint(x: b.minX, y: b.maxY))
        case .right: (NSPoint(x: b.maxX, y: b.minY), NSPoint(x: b.maxX, y: b.maxY))
        case .top: (NSPoint(x: b.minX, y: b.minY), NSPoint(x: b.maxX, y: b.minY))
        case .bottom: (NSPoint(x: b.minX, y: b.maxY), NSPoint(x: b.maxX, y: b.maxY))
        case .vertical: (NSPoint(x: b.midX, y: b.minY), NSPoint(x: b.midX, y: b.maxY))
        case .horizontal: (NSPoint(x: b.minX, y: b.midY), NSPoint(x: b.maxX, y: b.midY))
        case .diagonalDown: (NSPoint(x: b.minX, y: b.minY), NSPoint(x: b.maxX, y: b.maxY))
        case .diagonalUp: (NSPoint(x: b.minX, y: b.maxY), NSPoint(x: b.maxX, y: b.minY))
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.white.setFill()
        let paper = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control)
        paper.fill()
        if let fill = fill() { fill.setFill(); box.fill() }
        for side in sides {
            let (from, to) = ends(side)
            let path = NSBezierPath()
            path.move(to: from)
            path.line(to: to)
            if let line = line(side) {
                (NSColor(hex: line["color"]?.string ?? "") ?? .black).setStroke()
                stroke(from, to, line["kind"]?.string ?? "solid", width: max(1, (line["width"]?.length(in: .millimeter) ?? 0.12) * 2.83))
                continue
            } else {
                // 선이 없는 변도 누를 자리를 보인다. 대각선은 자리를 보이면 어지럽다.
                guard !side.isDiagonal else { continue }
                NSColor(white: 0.86, alpha: 1).setStroke()
            }
            path.stroke()
        }
        Palette.fieldBorder.setStroke()
        paper.stroke()
    }

    /// 여러 줄로 된 선은 나란히 긋는다. 얇아도 몇 줄인지 보이게 한 줄을 1포인트보다 얇게 하지 않는다.
    private func stroke(_ from: NSPoint, _ to: NSPoint, _ kind: String, width: CGFloat) {
        // 굵기와 사이의 비율. 홀수째가 사이다.
        let parts: [CGFloat]? = switch kind {
        case "double": [1, 1, 1]
        case "thin_thick", "thin3d", "thick3d": [1, 1, 2]
        case "thick_thin", "thin3d_reversed", "thick3d_reversed": [2, 1, 1]
        case "thin_thick_thin": [1, 1, 2, 1, 1]
        default: nil
        }
        let length = max(1, hypot(to.x - from.x, to.y - from.y))
        let across = NSPoint(x: -(to.y - from.y) / length, y: (to.x - from.x) / length)
        func line(_ offset: CGFloat, _ thick: CGFloat, _ dash: [CGFloat] = []) {
            let path = NSBezierPath()
            path.move(to: NSPoint(x: from.x + across.x * offset, y: from.y + across.y * offset))
            path.line(to: NSPoint(x: to.x + across.x * offset, y: to.y + across.y * offset))
            path.lineWidth = thick
            if !dash.isEmpty { path.setLineDash(dash, count: dash.count, phase: 0) }
            path.stroke()
        }
        if let parts {
            let unit = max(1, width / parts.reduce(0, +))
            var at = -unit * parts.reduce(0, +) / 2
            for (index, part) in parts.enumerated() {
                if index.isMultiple(of: 2) { line(at + unit * part / 2, unit * part) }
                at += unit * part
            }
            return
        }
        switch kind {
        case "dash": line(0, width, [5, 3])
        case "long_dash": line(0, width, [9, 3])
        case "dash_dot": line(0, width, [6, 2.5, 1.5, 2.5])
        case "dash_dot_dot": line(0, width, [6, 2.5, 1.5, 2.5, 1.5, 2.5])
        case "dot", "circle": line(0, width, [1.5, 2.5])
        case "wave", "double_wave":
            for offset in kind == "wave" ? [0] : [-1.75, 1.75] as [CGFloat] {
                let path = NSBezierPath()
                for step in 0...Int(length) {
                    let (t, up) = (CGFloat(step) / length, offset + sin(CGFloat(step) / 6 * 2 * .pi) * 1.25)
                    let point = NSPoint(x: from.x + (to.x - from.x) * t + across.x * up, y: from.y + (to.y - from.y) * t + across.y * up)
                    step == 0 ? path.move(to: point) : path.line(to: point)
                }
                path.lineWidth = 1
                path.stroke()
            }
        default: line(0, width)
        }
    }

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        let near = sides.map { side -> (BorderEditor.Side, CGFloat) in
            let (from, to) = ends(side)
            let (dx, dy) = (to.x - from.x, to.y - from.y)
            let t = min(1, max(0, ((point.x - from.x) * dx + (point.y - from.y) * dy) / (dx * dx + dy * dy)))
            let own = hypot(point.x - from.x - dx * t, point.y - from.y - dy * t)
            // 모서리와 한가운데에서는 대각선과 변이 만난다. 자주 쓰는 변이 먼저다.
            return (side, side.isDiagonal ? own + 6 : own)
        }
        if let best = near.min(by: { $0.1 < $1.1 }), best.1 < 14 { toggle(best.0) }
    }
}
