import AppKit
import DesignSystem
import DoocomKit

/// 명령 단추와 서식 칸을 만들고, 문서의 상태가 바뀔 때 함께 고친다. 리본·간결 도구 막대·속성 패널이 같은 것을 쓴다.
@MainActor
final class ControlSet {
    private weak var host: CommandHost?
    private var updates: [(DocumentState) -> Void] = []

    init(host: CommandHost) { self.host = host }

    func update(_ state: DocumentState) { updates.forEach { $0(state) } }

    /// 단추나 칸이 따라야 할 것을 하나 더한다.
    func follow(_ update: @escaping (DocumentState) -> Void) {
        updates.append(update)
        if let host { update(host.state) }
    }

    // MARK: 명령 단추

    /// `short`는 묶음의 이름이나 그림이 나머지를 말해 줄 때 쓰는 짧은 이름이다.
    func button(_ id: CommandID, _ look: ToolButton.Look = .icon, short: String? = nil) -> ToolButton {
        let command = CommandTable[id]
        let button = ToolButton(short ?? command.name, icon: command.icon, look: look, isToggle: command.check != nil) { [weak self] _ in self?.host?.perform(id) }
        follow { [weak self, weak button] state in
            guard let self, let button else { return }
            button.show(command.check?(state) ?? .off)
            self.explain(command, on: button, state)
        }
        return button
    }

    /// 누르면 고를 것들이 펼쳐지는 단추
    func menuButton(_ id: CommandID, _ menu: [CommandID], _ look: ToolButton.Look = .large) -> ToolButton {
        let command = CommandTable[id]
        let button = ToolButton(command.name, icon: command.icon, look: look) { [weak self] button in
            guard let self, let host = self.host else { return }
            let list = NSMenu()
            for own in menu { list.addItem(MainMenu.item(CommandTable[own], keymap: host.keymap)) }
            list.popUp(positioning: nil, at: NSPoint(x: 0, y: button.bounds.maxY + 4), in: button)
        }
        button.opensMenu = true
        follow { [weak self, weak button] state in
            guard let self, let button else { return }
            button.isEnabled = menu.contains { CommandTable[$0].unavailable(in: state) == nil }
            button.toolTip = self.tip(command, state)
        }
        return button
    }

    private func explain(_ command: Command, on button: NSButton, _ state: DocumentState) {
        let reason = command.unavailable(in: state)
        button.isEnabled = reason == nil
        button.toolTip = tip(command, state)
        // 보지 않은 답이 있다는 말(`hasNews`)을 지우지 않는다.
        if reason != nil || (button as? ToolButton)?.hasNews != true { button.setAccessibilityHelp(reason) }
    }

    private func tip(_ command: Command, _ state: DocumentState) -> String { Self.tip(command, state, host?.keymap) }

    /// 단추의 이름과 단축키, 쓸 수 없으면 그 까닭
    static func tip(_ command: Command, _ state: DocumentState, _ keymap: Keymap?) -> String {
        let keys = keymap?.shortcuts(of: command.id).first?.text
        return [[command.name(in: state), keys].compactMap { $0 }.joined(separator: "  "), command.unavailable(in: state)].compactMap { $0 }.joined(separator: "\n")
    }

    // MARK: 서식 칸

    /// 폭이 좁은 리본에서는 칸 안에 이름을 적고, 속성 패널에서는 이름을 옆에 따로 둔다.
    func field(_ field: FormatField, labeled: Bool = true, width: CGFloat? = nil) -> NSView {
        let label = { (text: String) in labeled ? text : nil }
        switch field {
        case .font:
            let own = FontField("글꼴", width: width ?? 148, families: { [weak self] in self?.host.map { $0.fonts.families(usedIn: $0.state) } ?? [] }) { [weak self] in self?.char("글꼴", "font", .string($0)) }
            follow {
                let (name, andMore) = $0.char.font("font")
                own.show(name, andMore: andMore, substitute: $0.substitute(for: name))
                own.isEnabled = $0.locked == nil
            }
            return own
        case .size:
            let sizes: [Double] = [8, 9, 10, 10.5, 11, 12, 13, 14, 15, 16, 18, 20, 24, 28, 32, 40, 54, 72]
            return number("글자 크기", .point, 1...4096, 1, presets: sizes, width: width ?? 68, usual: 10, .charFormat, "size")
        case .ratio: return number("장평", .percent, 50...200, 1, label: label("장평"), width: width ?? 90, usual: 100, .charFormat, "ratio")
        case .spacing: return number("자간", .percent, -50...50, 1, label: label("자간"), width: width ?? 82, .charFormat, "spacing")
        case .lineSpacing:
            return number("줄 간격", .percent, 0...500, 10, presets: [100, 130, 150, 160, 180, 200, 250, 300], label: label("줄 간격"), width: width ?? 108, usual: 160, .paraFormat, "line_spacing.percent")
        case .color:
            let own = ColorField("글자 색", icon: labeled ? .symbol("character") : nil) { [weak self] in self?.char("글자 색", "color", .string($0)) }
            follow { own.show($0.char["color"]?.string); own.isEnabled = $0.locked == nil }
            return own
        case .highlight:
            let own = ColorField("음영 색", icon: labeled ? .symbol("highlighter") : nil, allowsNone: true) { [weak self] in self?.char("음영 색", "shade", .string($0)) }
            follow { own.show($0.char["shade"]?.string); own.isEnabled = $0.locked == nil }
            return own
        }
    }

    /// 고른 칸이나 구역의 길이 하나를 바로 고치는 칸. `path`는 명령의 인자에서 부르는 길이다. `fallback`은 따로 정하지 않은 값이 따르는 곳이고, 값이 서로 달라 하나로 보일 수 없으면 쓰지 않는다.
    func length(_ name: String, _ range: ClosedRange<Double>, _ command: EngineName, _ path: String, fallback: EngineName? = nil) -> NumberField {
        let usual = { (state: DocumentState) in fallback.flatMap { state.details[$0]?[path] }?.length(in: .millimeter) }
        let value = { (state: DocumentState) in
            let own = state.details[command]
            return own?[path]?.length(in: .millimeter) ?? (own?.isMixed(path) == true ? nil : usual(state))
        }
        weak var field: NumberField?
        let send: @MainActor (Double) -> Void = { [weak self] new in
            guard let host = self?.host else { return }
            // 합친 칸 하나의 크기는 엔진이 답한 자리와 뜻(`whole`)을 그대로 돌려주어야 그 칸의 크기가 된다.
            var params = JSONValue.object((host.state.details[command]?.params.object ?? [:]).filter { ["from", "to", "whole"].contains($0.key) })
            params.set(path, .length(new, .millimeter))
            host.run(EngineCall(command, with: params.object ?? [:]).named(name))
            // 엔진이 거절했으면 친 값이 아니라 문서의 값을 보인다.
            field?.show(value(host.state))
        }
        let own = NumberField(name, unit: .millimeter, range: range, step: 1, width: 96, usual: range.lowerBound, refusal: .clamps, change: send)
        field = own
        own.startsFrom = { [weak self] in self?.host.flatMap { usual($0.state) } }
        own.movesEach = [.tableResizeColumns, .tableResizeRows].contains(command)
        // 값이 서로 다르면 화살표는 저마다의 지금 값에서 옮긴다.
        own.adjust = { [weak self] by in
            guard let host = self?.host, value(host.state) == nil else { return false }
            if let axis = [EngineName.tableResizeColumns: "column", .tableResizeRows: "row"][command] {
                host.run(EngineCall(.tableMoveBorder) { TableLines.nudge($0, axis, by) }.named(name))
            } else { send(max(range.lowerBound, (usual(host.state) ?? range.lowerBound) + by)) }
            return true
        }
        own.onFinish = { [weak self] in self?.host?.returnToDocument() }
        follow {
            own.isEnabled = $0.locked == nil && (command == .pageSetup || $0.context.table != nil)
            own.show(value($0))
        }
        return own
    }

    /// 고른 칸의 글을 위, 가운데, 아래에 놓는다.
    func cellAlignment() -> IconPicker {
        let own = IconPicker("세로 정렬", Dialogs.cellAlignments.map { .init($0.0.string ?? "", $0.1, $0.2) }) { [weak self] in
            self?.host?.run(EngineCall(.cellFormat, with: ["set": ["vertical_alignment": .string($0)]]).named("세로 정렬"))
        }
        follow {
            own.isEnabled = $0.locked == nil && $0.context.table != nil
            own.show($0.details[.cellFormat]?["set.vertical_alignment"]?.string)
        }
        return own
    }

    /// 글자나 문단 모양의 값 하나를 바로 고치는 숫자 칸. 길이 단위면 길이로, 아니면 수로 보낸다.
    func number(
        _ name: String, _ unit: MeasureUnit, _ range: ClosedRange<Double>, _ step: Double, presets: [Double] = [], label: String? = nil, width: CGFloat = 96, usual: Double = 0, _ command: EngineName, _ path: String
    ) -> NumberField {
        let isLength = unit == .point || unit == .millimeter
        let own = NumberField(name, unit: unit, range: range, step: step, presets: presets, label: label, width: width, usual: usual, refusal: .clamps) { [weak self] value in
            var set: JSONValue = [:]
            set.set(path, isLength ? .length(value, unit) : .number(value))
            self?.host?.run(EngineCall(command, with: ["set": set]).named(name))
        }
        let isPara = command == .paraFormat
        if let key = Self.adjustable[path] {
            own.movesEach = true
            own.adjust = { [weak self] by in
                guard let host = self?.host else { return false }
                let properties = isPara ? host.state.para : host.state.char
                // "고정 값" 줄 간격처럼 다른 꼴의 값이면 더할 것이 없다.
                guard properties.hangul(path) != nil || properties.isMixed(path) || properties.isMixed(key) else { return false }
                host.run(EngineCall(isPara ? .paraAdjust : .charAdjust, with: ["by": [key: isLength ? .length(by, unit) : .number(by)]]).named(name))
                return true
            }
        }
        own.onFinish = { [weak self] in self?.host?.returnToDocument() }
        follow { state in
            let properties = isPara ? state.para : state.char
            own.em = state.em
            own.isEnabled = state.locked == nil
            own.show(isLength ? properties[path]?.length(in: unit) : properties.hangul(path)?.number)
        }
        return own
    }

    /// `char.adjust`와 `para.adjust`가 지금 값에 더할 수 있는 것들. 값은 거기서 부르는 이름이다.
    private static let adjustable = ["size": "size", "ratio": "ratio", "spacing": "spacing", "margin_left": "margin_left", "margin_right": "margin_right", "indent": "indent", "line_spacing.percent": "line_spacing"]

    private func char(_ name: String, _ key: String, _ value: JSONValue) { host?.run(EngineCall(.charFormat, with: ["set": [key: value]]).named(name)) }
}
