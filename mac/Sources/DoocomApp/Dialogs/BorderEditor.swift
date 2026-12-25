import AppKit
import DesignSystem
import DoocomKit

/// 테두리를 그림에서 눌러 정한다. 선의 종류·굵기·색을 고른 뒤 변을 누른다.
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
    private let sides: [Side]
    private var pen: [String: JSONValue] = ["kind": "solid", "width": "0.12mm", "color": "#000000"]

    init(_ scope: FormScope, _ sides: [Side], fill: String, line current: @escaping (Side) -> JSONValue?, draw: @escaping (Side, JSONValue) -> Void) {
        (self.scope, self.sides, self.current, self.draw) = (scope, sides, current, draw)
        let inner = sides.count > 4
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.horizontal, .top, Space.huge)

        let kind = ChoiceField("선 종류", Dialogs.lineKinds.map { .init($0.0, $0.1) }) { [weak self] in self?.pen["kind"] = .string($0) }
        kind.show("solid")
        let width = ChoiceField("굵기", Dialogs.lineWidths.map { .init("\($0)mm", "\($0) mm") }) { [weak self] in self?.pen["width"] = .string($0) }
        width.show("0.12mm")
        let color = ColorField("선 색") { [weak self] in self?.pen["color"] = .string($0) }
        color.show("#000000")
        let line = { (name: String, control: NSView) in row([Label(name, Typeface.body, Palette.secondaryText).fixed(width: 30), control]) }
        let presets = row([preset("없음", []), preset("바깥쪽", [.left, .right, .top, .bottom])] + (inner ? [preset("모두", [.left, .right, .top, .bottom, .vertical, .horizontal])] : []), spacing: Space.tiny)
        let toggles = PickSides(sides) { [weak self] in self?.toggle($0) } isOn: { current($0).map { $0 != "none" } }
        scope.model.watch { [weak toggles] in toggles?.refresh() }
        addArrangedSubview(column([line("종류", kind), line("굵기", width), line("색", color), presets], spacing: Space.small))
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
        draw(side, sameAsPen(side) ? "none" : .object(pen))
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
        toolTip = "변을 누르면 선이 켜지고 꺼집니다"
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
                path.lineWidth = max(1, (line["width"]?.length(in: .millimeter) ?? 0.12) * 2.83)
                (NSColor(hex: line["color"]?.string ?? "") ?? .black).setStroke()
                switch line["kind"]?.string {
                case "dash", "dash_dot", "dash_dot_dot", "long_dash": path.setLineDash([5, 3], count: 2, phase: 0)
                case "dot", "circle": path.setLineDash([1.5, 2.5], count: 2, phase: 0)
                default: break
                }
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

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        let near = sides.filter { !$0.isDiagonal }.map { side -> (BorderEditor.Side, CGFloat) in
            let (from, to) = ends(side)
            return (side, from.x == to.x ? abs(point.x - from.x) : abs(point.y - from.y))
        }
        if let best = near.min(by: { $0.1 < $1.1 }), best.1 < 14 { toggle(best.0) }
    }
}
