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
            button.toolTip = self.tip(command, state)
        }
        return button
    }

    private func explain(_ command: Command, on button: NSButton, _ state: DocumentState) {
        let reason = command.unavailable(in: state)
        button.isEnabled = reason == nil
        button.toolTip = tip(command, state)
        button.setAccessibilityHelp(reason)
    }

    private func tip(_ command: Command, _ state: DocumentState) -> String {
        let keys = host?.keymap.shortcuts(of: command.id).first?.text
        return [[command.name, keys].compactMap { $0 }.joined(separator: "  "), command.unavailable(in: state)].compactMap { $0 }.joined(separator: "\n")
    }

    // MARK: 서식 칸

    /// 폭이 좁은 리본에서는 칸 안에 이름을 적고, 속성 패널에서는 이름을 옆에 따로 둔다.
    func field(_ field: FormatField, labeled: Bool = true, width: CGFloat? = nil) -> NSView {
        let label = { (text: String) in labeled ? text : nil }
        switch field {
        case .font:
            let own = FontField("글꼴", width: width ?? 148, families: { [weak self] in self?.host.map { $0.fonts.families(usedIn: $0.state) } ?? [] }) { [weak self] in self?.char("font", .string($0)) }
            bind(.charShape, own) { own.show($0.char?.string("font")); own.isEnabled = $1 }
            return own
        case .size:
            let sizes: [Double] = [8, 9, 10, 10.5, 11, 12, 13, 14, 15, 16, 18, 20, 24, 28, 32, 40, 54, 72]
            return number("글자 크기", .point, 1...4096, 1, presets: sizes, width: width ?? 68, .charShape, "size_pt") { $0.char }
        case .ratio:
            return number("장평", .percent, 50...200, 1, label: label("장평"), width: width ?? 90, .charShape, "ratio") { $0.char }
        case .spacing:
            return number("자간", .percent, -50...50, 1, label: label("자간"), width: width ?? 82, .charShape, "spacing") { $0.char }
        case .lineSpacing:
            return number("줄 간격", .percent, 0...500, 10, presets: [100, 130, 150, 160, 180, 200, 250, 300], label: label("줄 간격"), width: width ?? 108, .paraShape, "line_spacing") { $0.para }
        case .color:
            let own = ColorField("글자 색", icon: labeled ? .symbol("character") : nil) { [weak self] in self?.char("color", .string($0)) }
            bind(.charShape, own) { own.show($0.char?.string("color")); own.isEnabled = $1 }
            return own
        case .highlight:
            let own = ColorField("음영 색", icon: labeled ? .symbol("highlighter") : nil, allowsNone: true) { [weak self] in self?.char("shade", .string($0)) }
            bind(.charShape, own) { own.show($0.char?.string("shade")); own.isEnabled = $1 }
            return own
        }
    }

    /// 문단 모양처럼 이름이 있는 값 하나를 바로 고치는 숫자 칸
    func number(
        _ name: String, _ unit: MeasureUnit, _ range: ClosedRange<Double>, _ step: Double, presets: [Double] = [], label: String? = nil, width: CGFloat = 96,
        _ command: EngineName, _ key: String, from properties: @escaping (DocumentState) -> Properties?
    ) -> NumberField {
        let own = NumberField(name, unit: unit, range: range, step: step, presets: presets, label: label, width: width) { [weak self] in
            self?.host?.run(EngineCall(command) { [value = JSONValue.number($0)] _ in [key: value] })
        }
        bind(command, own) {
            own.em = $0.em
            own.show(properties($0)?.number(key))
            own.isEnabled = $1
        }
        return own
    }

    private func char(_ key: String, _ value: JSONValue) { host?.run(EngineCall(.charShape, with: [key: value])) }

    /// 엔진에 없는 명령의 칸은 끄고 까닭을 말한다.
    private func bind(_ command: EngineName, _ view: NSView, _ show: @escaping (DocumentState, Bool) -> Void) {
        let name = view.toolTip ?? ""
        follow { [weak view] state in
            let isKnown = state.engineCommands.contains(command)
            show(state, isKnown)
            view?.toolTip = isKnown ? name : name + "\n" + Need.notReady
        }
    }
}
