import AppKit
import DesignSystem
import DoocomKit

/// 탭 한 장의 칸들
@MainActor
final class FormView: NSView {
    private let model: FormModel
    private let tab: DialogSpec.Tab
    private let fonts: FontCatalog
    /// 언어마다 다를 수 있는 칸이 보여 줄 언어
    private var language = "all"
    /// 지금 만드는 절에서 이름이 차지하는 폭. 글을 넣는 칸은 나머지를 모두 쓴다.
    private var labelColumn: CGFloat = 0
    /// Tab으로 도는 차례. 줄을 더하고 빼는 칸이 있어 물을 때마다 센다.
    var stops: [NSView] { stopMakers.flatMap { $0() } }
    private var stopMakers: [() -> [NSView]] = []

    init(_ tab: DialogSpec.Tab, model: FormModel, fonts: FontCatalog, width: CGFloat) {
        (self.model, self.tab, self.fonts) = (model, tab, fonts)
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
            // 같은 이름의 칸(여백의 위와 정렬의 위)이 어느 절의 것인지 화면을 읽어 줄 때도 알 수 있게 한다.
            stack.setAccessibilityElement(true)
            stack.setAccessibilityRole(.group)
            stack.setAccessibilityLabel(title)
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
                if !isWide, Self.labelWidth(field) > 0 { line.addArrangedSubview(name(field).fixed(width: labels[index])) }
                line.addArrangedSubview(index + 1 < fields.count && !Self.isChecks(fields) ? padded(views[index], to: widths[index]) : views[index])
            }
            if !isWide {
                // 끝까지 채우는 칸이 빈칸과의 사이만큼 모자라 보이지 않게 한다.
                line.arrangedSubviews.last.map { line.setCustomSpacing(0, after: $0) }
                line.addArrangedSubview(spacer())
            }
            stack.addArrangedSubview(line)
            line.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }
        return stack
    }

    /// 칸의 이름. 칸이 꺼지면 이름도 함께 옅어진다.
    private func name(_ field: Field) -> NSView {
        let own = Label(field.label, Typeface.body, Palette.secondaryText)
        let scope = model.scope(field.source ?? tab.source)
        model.watch { [weak own] in own?.textColor = field.enabled?(scope) ?? true ? Palette.secondaryText : Palette.disabledText }
        return own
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

    private static func isChecks(_ fields: [Field]) -> Bool { fields.contains(where: isCheck) }

    /// 이름이 체크 상자 뒤에 붙는 칸
    private static func isCheck(_ field: Field) -> Bool {
        switch field.kind {
        case .check, .presence: true
        default: false
        }
    }

    /// 이름 없이 한 줄을 다 쓰는 칸
    private static func isWide(_ field: Field) -> Bool {
        switch field.kind {
        case .note: true
        case .custom: field.label.isEmpty
        default: isCheck(field)
        }
    }

    private static func labelWidth(_ field: Field) -> CGFloat {
        guard !isCheck(field), !field.label.isEmpty else { return 0 }
        return (field.label as NSString).size(withAttributes: [.font: Typeface.body]).width.rounded(.up) + 2
    }

    // MARK: 칸

    private func make(_ field: Field, width: CGFloat) -> NSView {
        let scope = model.scope(field.source ?? tab.source)
        let path = field.path
        // 배포용 문서에서는 문서를 고치는 칸을 끈다.
        let canChange = model.state.engine.editable || scope.source.command == nil
        let set = { [weak self] (value: JSONValue) in
            if field.isPerLanguage, let self { scope.set(path, value, language: self.language) } else { scope.set(path, value) }
        }
        let value = { [weak self] () -> JSONValue? in field.isPerLanguage ? scope.value(path, language: self?.language ?? "all") : scope[path] }
        /// 값이 바뀔 때마다 칸을 고친다. 켜고 끄는 것까지 함께 한다.
        func follow<V: NSView>(_ view: V, stops: [NSView]? = nil, _ show: @escaping (V, Bool) -> Void) -> V {
            model.watch { [weak view] in view.map { show($0, canChange && field.enabled?(scope) ?? true) } }
            let stops = stops ?? [view]
            stopMakers.append { stops }
            return view
        }
        func numberField(_ unit: MeasureUnit, _ range: ClosedRange<Double>, _ step: Double, read: @escaping (JSONValue) -> Double?, write: @escaping (Double) -> JSONValue) -> NSView {
            let own = scope.numberField(field.label, unit: unit, range: range, step: step, width: field.width ?? 92, usual: field.usual) { set(write($0)) }
            return follow(own, stops: [own.input]) {
                $0.show(value().flatMap(read))
                $0.isEnabled = $1
                // 문서에 아직 없는 값이면 정하지 않았을 때의 값을 옅게 보인다. 섞인 값은 빈 채로 둔다.
                if let usual = field.usual { $0.input.placeholderString = value() == nil && !scope.properties.isMixed(path) ? Measure.text(usual, unit) : nil }
            }
        }
        /// 고를 것들의 값은 글이 아닐 수도 있어 차례로 가리킨다.
        func index(_ values: [JSONValue]) -> String? { value().flatMap { own in values.firstIndex(of: own).map(String.init) } }
        switch field.kind {
        case .length(let unit, let range, let step): return numberField(unit, range, step, read: { $0.length(in: unit).map { Field.nominal($0, among: field.nominal) } }, write: { .length($0, unit) })
        case .number(let unit, let range, let step): return numberField(unit, range, step, read: \.number, write: { .number($0) })
        case .restart(let range):
            let number = scope.numberField("\(field.label) 새 번호", unit: .count, range: range, width: 72, usual: 1) { set(.number($0)) }
            let kind = ChoiceField(field.label, [.init("none", "앞에서 이어서"), .init("new", "새 번호로 시작")], width: 128) {
                // 이미 새 번호인 것을 다시 골라도 그 번호는 그대로다.
                if $0 == "none" { set("none") } else if value()?.number == nil { set(1) }
            }
            return follow(row([kind, number], spacing: Space.small), stops: [kind, number.input]) { _, isOn in
                let own = value()
                kind.show(own == nil ? nil : own == "none" ? "none" : "new")
                number.show(own?.number)
                (kind.isEnabled, number.isEnabled, number.isHidden) = (isOn, isOn && own?.number != nil, own?.number == nil)
            }
        case .choice(let options):
            let own = ChoiceField(field.label, options.enumerated().map { .init("\($0.offset)", $0.element.title) }, width: field.width) { Int($0).map { set(options[$0].value) } }
            return follow(own) { $0.show(index(options.map(\.value))); $0.isEnabled = $1 }
        case .icons(let options, let named):
            let own = IconPicker(field.label, options.enumerated().map { .init("\($0.offset)", $0.element.title, $0.element.icon) }, named: named) { Int($0).map { set(options[$0].value) } }
            return follow(own, stops: own.subviews) { $0.show(index(options.map(\.value))); $0.isEnabled = $1 }
        case .check: return follow(CheckBox(field.label) { set(.bool($0)) }) { $0.show(scope.properties.isMixed(path) ? nil : value()?.bool ?? false); $0.isEnabled = $1 }
        case .presence(let on):
            return follow(CheckBox(field.label) { set($0 ? on : "none") }) { $0.show(scope.properties.isMixed(path) ? nil : scope.isOn(path)); $0.isEnabled = $1 }
        case .line(let on):
            let own = ChoiceField(field.label, ([("none", "없음")] + Dialogs.lineKinds).map { .init($0.0, $0.1) }) {
                // 없던 선을 그으면 엔진이 채울 굵기와 색을 칸에도 바로 보인다.
                if $0 == "none" { return scope.set(path, "none") }
                guard scope[path] == "none" else { return scope.set(path + ".kind", .string($0)) }
                var new = on
                new.set("kind", .string($0))
                scope.set(path, new)
            }
            return follow(own) { $0.show(scope[path] == "none" ? "none" : scope[path + ".kind"]?.string); $0.isEnabled = $1 }
        case .color(let allowsNone): return follow(ColorField(field.label, allowsNone: allowsNone) { set(.string($0)) }) { $0.show(value()?.string); $0.isEnabled = $1 }
        case .font(let empty):
            let own = FontField(field.label, width: field.width ?? 200, emptyText: empty, families: { [fonts, model] in fonts.families(usedIn: model.state) }) { set(.string($0)) }
            own.takesFocus = true
            return follow(own) { [weak self, model] in
                // 대표를 볼 때는 도구의 글꼴 칸과 같은 것을 말한다.
                let (name, andMore) = field.isPerLanguage && self?.language ?? "all" == "all" ? scope.properties.font(path) : (value()?.string, false)
                $0.show(name, andMore: andMore, substitute: model.state.substitute(for: name))
                $0.isEnabled = $1
            }
        case .text(let placeholder, let isOptional):
            let own = TextBox(field.label, placeholder: placeholder, width: field.width ?? width - labelColumn - Space.small) { set(.string(isOptional && $0.isEmpty ? "none" : $0)) }
            own.pieces = field.pieces
            return follow(own, stops: [own.input]) {
                let own = value()?.string ?? ""
                let text = isOptional && own == "none" ? "" : own
                if $0.text != text { $0.text = text }
                $0.isEnabled = $1
            }
        case .secret:
            let own = TextBox(field.label, isSecret: true, width: field.width ?? width - labelColumn - Space.small) { set(.string($0)) }
            stopMakers.append { [own.input] }
            return own
        case .fact(let text):
            let own = Label("", Typeface.body)
            own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            own.isSelectable = true
            return follow(own, stops: []) { [model] own, _ in own.stringValue = text(model) }
        case .note(let text):
            let own = Label(text, Typeface.label, Palette.secondaryText, wraps: true)
            own.preferredMaxLayoutWidth = width
            return own
        case .language:
            let own = ChoiceField(field.label, FormScope.languages.map { .init($0.key, $0.name) }) { [weak self] in
                self?.language = $0
                self?.model.notify()
            }
            own.show(language)
            stopMakers.append { [own] }
            return own
        case .custom(let make):
            let own = make(scope)
            stopMakers.append { Self.focusable(in: own) }
            return own
        }
    }

    static func focusable(in view: NSView) -> [NSView] {
        if let field = view as? NSTextField { return field.isEditable ? [field] : [] }
        if view is ChoiceField || view is CheckBox || view is ColorField || view is TabStrip || view is PushButton || view is PickGrid { return [view] }
        if let button = view as? ToolButton { return button.takesFocus || KeyboardNavigation.isOn() ? [button] : [] }
        if let font = view as? FontField { return font.takesFocus ? [font] : [] }
        return view.subviews.flatMap(focusable)
    }
}
