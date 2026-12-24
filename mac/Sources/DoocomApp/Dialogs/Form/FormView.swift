import AppKit
import DesignSystem
import DoocomKit

/// 탭 한 장의 칸들
@MainActor
final class FormView: NSView {
    private let scope: FormScope
    private let fonts: FontCatalog
    /// 언어마다 다를 수 있는 칸이 보여 줄 언어
    private var language = "all"
    /// 지금 만드는 절에서 이름이 차지하는 폭. 글을 넣는 칸은 나머지를 모두 쓴다.
    private var labelColumn: CGFloat = 0
    /// Tab으로 도는 차례
    private(set) var stops: [NSView] = []

    init(_ tab: DialogSpec.Tab, model: FormModel, fonts: FontCatalog, width: CGFloat) {
        scope = model.scope(tab.command)
        self.fonts = fonts
        super.init(frame: .zero)
        let stack = column([], spacing: Space.large)
        for section in tab.sections {
            let own = make(section, width: width)
            stack.addArrangedSubview(own)
            own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }
        stack.pin(to: self)
        widthAnchor.constraint(equalToConstant: width).isActive = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    private func make(_ section: DialogSpec.Section, width: CGFloat) -> NSView {
        let stack = column([], spacing: Space.small)
        if let title = section.title {
            let head = row([Label(title, Typeface.strong), rule()], spacing: Space.small)
            stack.addArrangedSubview(head)
            head.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }
        // 위아래로 같은 자리에 있는 칸들의 이름 폭을 맞춘다.
        let columns = section.rows.filter { $0.count > 1 || !Self.isWide($0[0]) }
        let count = columns.map(\.count).max() ?? 1
        let labels = (0..<count).map { index in columns.compactMap { $0.indices.contains(index) ? Self.labelWidth($0[index]) : nil }.max() ?? 0 }
        labelColumn = labels.first ?? 0
        let controls = section.rows.map { $0.map { make($0, width: width) } }
        // 뒤에 다른 칸이 오는 칸은 그 열에서 가장 넓은 칸의 폭을 차지해, 다음 열이 한 줄로 선다. 체크 상자만 있는 줄은 저마다의 폭대로 둔다.
        let widths = (0..<count).map { index in
            zip(section.rows, controls).compactMap { fields, views in fields.count > index + 1 && !Self.isChecks(fields) ? views[index].fittingSize.width : nil }.max() ?? 0
        }
        for (fields, views) in zip(section.rows, controls) {
            let isWide = fields.count == 1 && Self.isWide(fields[0])
            let line = row([], spacing: Space.small)
            for (index, field) in fields.enumerated() {
                if index > 0 { line.setCustomSpacing(Space.huge, after: line.arrangedSubviews.last!) }
                // 켜고 끄는 칸은 이름이 뒤에 붙으므로 앞의 자리를 비우지 않는다.
                if !isWide, Self.labelWidth(field) > 0 { line.addArrangedSubview(Label(field.label, Typeface.body, Palette.secondaryText).fixed(width: labels[index])) }
                line.addArrangedSubview(index + 1 < fields.count && !Self.isChecks(fields) ? padded(views[index], to: widths[index]) : views[index])
            }
            if !isWide { line.addArrangedSubview(spacer()) }
            stack.addArrangedSubview(line)
            line.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }
        return stack
    }

    private func rule() -> NSView {
        let line = Hairline()
        line.setContentHuggingPriority(.init(1), for: .horizontal)
        return line
    }

    private func padded(_ view: NSView, to width: CGFloat) -> NSView {
        guard view.fittingSize.width < width else { return view }
        let holder = NSView().fixed(width: width)
        view.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(view)
        NSLayoutConstraint.activate([view.leadingAnchor.constraint(equalTo: holder.leadingAnchor), view.topAnchor.constraint(equalTo: holder.topAnchor), view.bottomAnchor.constraint(equalTo: holder.bottomAnchor)])
        return holder
    }

    private static func isChecks(_ fields: [Field]) -> Bool { fields.contains { if case .check = $0.kind { true } else { false } } }

    /// 이름 없이 한 줄을 다 쓰는 칸
    private static func isWide(_ field: Field) -> Bool {
        switch field.kind {
        case .note, .custom, .check: true
        default: false
        }
    }

    private static func labelWidth(_ field: Field) -> CGFloat {
        if case .check = field.kind { return 0 }
        guard !field.label.isEmpty else { return 0 }
        return (field.label as NSString).size(withAttributes: [.font: Typeface.body]).width.rounded(.up) + 2
    }

    // MARK: 칸

    private func make(_ field: Field, width: CGFloat) -> NSView {
        let key = field.key
        let set = { [weak self] (value: JSONValue) in
            guard let self else { return }
            if field.isPerLanguage { self.scope.set(key, value, language: self.language) } else { self.scope.set(key, value) }
        }
        let value = { [weak self] () -> JSONValue? in
            guard let self else { return nil }
            return field.isPerLanguage ? self.scope.value(key, language: self.language) : self.scope.values.values[key]
        }
        func follow(_ update: @escaping (Bool) -> Void) {
            scope.model.watch { [scope] in update(field.enabled?(scope) ?? true) }
        }
        switch field.kind {
        case .number(let unit, let range, let step):
            let own = NumberField(field.label, unit: unit, range: range, step: step, width: field.width ?? 92) { set(.number($0)) }
            own.em = scope.model.state.em
            follow { own.show(value()?.number); own.isEnabled = $0 }
            stops.append(own.input)
            return own
        case .choice(let options):
            let own = ChoiceField(field.label, options, width: field.width) { set(.string($0)) }
            follow { own.show(value()?.string); own.isEnabled = $0 }
            stops.append(own)
            return own
        case .icons(let options):
            let own = IconPicker(field.label, options) { set(.string($0)) }
            follow { own.show(value()?.string); own.isEnabled = $0 }
            stops += own.subviews
            return own
        case .check:
            let own = CheckBox(field.label) { set(.bool($0)) }
            follow { own.show(value() == .null ? nil : value()?.bool ?? false); own.isEnabled = $0 }
            stops.append(own)
            return own
        case .color(let allowsNone):
            let own = ColorField(field.label, allowsNone: allowsNone) { set(.string($0)) }
            follow { own.show(value()?.string); own.isEnabled = $0 }
            stops.append(own)
            return own
        case .font(let empty):
            let own = FontField(field.label, width: field.width ?? 200, emptyText: empty, families: { [fonts, scope] in fonts.families(usedIn: scope.model.state) }) { set(.string($0)) }
            own.takesFocus = true
            follow { own.show(value()?.string); own.isEnabled = $0 }
            stops.append(own)
            return own
        case .text(let placeholder):
            let own = TextBox(field.label, placeholder: placeholder, width: field.width ?? width - labelColumn - Space.small) { set(.string($0)) }
            follow { if own.input.currentEditor() == nil { own.text = value()?.string ?? "" }; own.isEnabled = $0 }
            stops.append(own.input)
            return own
        case .secret:
            let own = TextBox(field.label, isSecret: true, width: field.width ?? width - labelColumn - Space.small) { set(.string($0)) }
            stops.append(own.input)
            return own
        case .fact(let text):
            let own = Label("", Typeface.body)
            own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            own.isSelectable = true
            follow { [scope] _ in own.stringValue = text(scope.model) }
            return own
        case .note(let text):
            let own = Label(text, Typeface.label, Palette.secondaryText, wraps: true)
            own.preferredMaxLayoutWidth = width
            return own
        case .language:
            let own = ChoiceField(field.label, FormScope.languages.map { .init($0.key, $0.name) }) { [weak self] in
                self?.language = $0
                self?.scope.model.notify()
            }
            own.show(language)
            stops.append(own)
            return own
        case .custom(let make):
            let own = make(scope)
            stops += Self.focusable(in: own)
            return own
        }
    }

    static func focusable(in view: NSView) -> [NSView] {
        if let field = view as? NSTextField { return field.isEditable ? [field] : [] }
        if view is ChoiceField || view is CheckBox || view is ColorField || view is TabStrip || view is PushButton || view is PickGrid { return [view] }
        if let button = view as? ToolButton { return button.takesFocus ? [button] : [] }
        if let font = view as? FontField { return font.takesFocus ? [font] : [] }
        return view.subviews.flatMap(focusable)
    }
}
