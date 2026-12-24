import AppKit
import DesignSystem
import DoocomKit

/// 테두리를 그림에서 눌러 정한다. 선의 종류·굵기·색을 고른 뒤 변을 누른다.
@MainActor
final class BorderEditor: NSStackView {
    /// 엔진에 보내는 이름: `borders`의 열쇠
    enum Side: String, CaseIterable {
        case left, right, top, bottom, vertical, horizontal
        case diagonalDown = "diagonal-down"
        case diagonalUp = "diagonal-up"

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

    private static let widths = [0.1, 0.12, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.7, 1, 1.5, 2, 3]
    private let scope: FormScope
    private let sides: [Side]
    private var pen: [String: JSONValue] = ["kind": "solid", "width_mm": 0.12, "color": "#000000"]

    /// `inner`면 여러 셀을 고른 것이라 안쪽 선과 대각선도 정한다.
    init(_ scope: FormScope, inner: Bool) {
        self.scope = scope
        sides = inner ? Side.allCases : [.left, .right, .top, .bottom]
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.horizontal, .top, Space.huge)

        let kind = ChoiceField("선 종류", Dialogs.lineKinds.map { .init($0.0, $0.1) }) { [weak self] in self?.pen["kind"] = .string($0) }
        kind.show("solid")
        let width = ChoiceField("굵기", Self.widths.map { .init("\($0)", Measure.text($0, .millimeter)) }) { [weak self] in self?.pen["width_mm"] = .number(Double($0) ?? 0.12) }
        width.show("0.12")
        let color = ColorField("선 색") { [weak self] in self?.pen["color"] = .string($0) }
        color.show("#000000")
        let line = { (name: String, control: NSView) in row([Label(name, Typeface.body, Palette.secondaryText).fixed(width: 30), control]) }
        let presets = row([preset("없음", []), preset("바깥쪽", [.left, .right, .top, .bottom])] + (inner ? [preset("모두", [.left, .right, .top, .bottom, .vertical, .horizontal])] : []), spacing: Space.tiny)
        let toggles = PickSides(sides) { [weak self] in self?.toggle($0) } isOn: { [weak self] in self?.line($0) != nil }
        scope.model.watch { [weak toggles] in toggles?.refresh() }
        addArrangedSubview(column([line("종류", kind), line("굵기", width), line("색", color), presets], spacing: Space.small))
        let picture = BorderPicture(scope: scope, sides: sides) { [weak self] in self?.toggle($0) }
        addArrangedSubview(row([picture, toggles], spacing: Space.medium, align: .top))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private func line(_ side: Side) -> [String: JSONValue]? { scope.values.values["borders"]?[side.rawValue]?.object }

    private func preset(_ title: String, _ on: [Side]) -> ToolButton {
        let own = ToolButton(title, icon: nil, look: .menu) { [weak self] _ in
            guard let self else { return }
            self.scope.set("borders", .object(Dictionary(uniqueKeysWithValues: self.sides.map { ($0.rawValue, on.contains($0) ? .object(self.pen) : .null) })))
        }
        own.takesFocus = true
        return own
    }

    /// 지금 펜과 같은 선이면 지우고, 아니면 그 선으로 바꾼다.
    private func toggle(_ side: Side) {
        var all = scope.values.values["borders"]?.object ?? [:]
        all[side.rawValue] = line(side) == pen ? .null : .object(pen)
        scope.set("borders", .object(all))
    }
}

/// 변의 이름으로 켜고 끄는 단추들. 그림을 누르기 어려운 사람도 같은 일을 할 수 있다.
@MainActor
private final class PickSides: NSStackView {
    private var buttons: [(BorderEditor.Side, CheckBox)] = []
    private let isOn: (BorderEditor.Side) -> Bool

    init(_ sides: [BorderEditor.Side], toggle: @escaping (BorderEditor.Side) -> Void, isOn: @escaping (BorderEditor.Side) -> Bool) {
        self.isOn = isOn
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.vertical, .leading, 3)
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
    private let scope: FormScope
    private let sides: [BorderEditor.Side]
    private let toggle: (BorderEditor.Side) -> Void

    init(scope: FormScope, sides: [BorderEditor.Side], toggle: @escaping (BorderEditor.Side) -> Void) {
        (self.scope, self.sides, self.toggle) = (scope, sides, toggle)
        super.init(frame: .zero)
        fixed(width: 124, height: 124)
        scope.model.watch { [weak self] in self?.needsDisplay = true }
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
        if let fill = NSColor(hex: scope.string("fill")) { fill.setFill(); box.fill() }
        for side in sides {
            let (from, to) = ends(side)
            let path = NSBezierPath()
            path.move(to: from)
            path.line(to: to)
            if let line = scope.values.values["borders"]?[side.rawValue]?.object {
                path.lineWidth = max(1, (line["width_mm"]?.number ?? 0.12) * 2.83)
                (NSColor(hex: line["color"]?.string ?? "") ?? .black).setStroke()
                switch line["kind"]?.string {
                case "dash", "dash-dot", "dash-dot-dot": path.setLineDash([5, 3], count: 2, phase: 0)
                case "dot": path.setLineDash([1.5, 2.5], count: 2, phase: 0)
                default: break
                }
            } else {
                // 선이 없는 변도 누를 자리를 보인다. 대각선은 자리를 보이면 어지럽다.
                guard side != .diagonalDown, side != .diagonalUp else { continue }
                NSColor(white: 0.86, alpha: 1).setStroke()
            }
            path.stroke()
        }
        Palette.fieldBorder.setStroke()
        paper.stroke()
    }

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        let near = sides.filter { $0 != .diagonalDown && $0 != .diagonalUp }.map { side -> (BorderEditor.Side, CGFloat) in
            let (from, to) = ends(side)
            return (side, from.x == to.x ? abs(point.x - from.x) : abs(point.y - from.y))
        }
        if let best = near.min(by: { $0.1 < $1.1 }), best.1 < 14 { toggle(best.0) }
    }
}
