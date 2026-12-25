import AppKit
import DesignSystem
import DoocomKit

/// 대화상자의 화면: 제목, 탭, 칸, 미리보기, 단추
@MainActor
final class DialogView: Surface {
    static let margin: CGFloat = 20

    let spec: DialogSpec
    let model: FormModel
    private let forms: [FormView]
    private var strip: TabStrip?
    private let problem = Label(" ", Typeface.body, wraps: true)
    private(set) var confirm: PushButton!
    private(set) var cancel: PushButton!
    private var extras: [PushButton] = []
    var onConfirm: () -> Void = {}
    var onCancel: () -> Void = {}
    var onExtra: (Int) -> Void = { _ in }

    init(_ spec: DialogSpec, model: FormModel, fonts: FontCatalog) {
        (self.spec, self.model) = (spec, model)
        for (source, usual) in spec.usual { model.start(source, usual) }
        forms = spec.tabs.map { FormView($0, model: model, fonts: fonts, width: spec.width) }
        super.init(Palette.panel)
        confirm = PushButton(spec.confirmTitle?(model) ?? spec.confirm, isPrimary: true, key: "\r") { [weak self] in self?.onConfirm() }
        cancel = PushButton(spec.cancel, key: "\u{1b}") { [weak self] in self?.onCancel() }
        extras = spec.extras.enumerated().map { index, extra in PushButton(extra.title(model)) { [weak self] in self?.onExtra(index) } }

        let head = Label(spec.title, Typeface.title)
        let stack = column([head], spacing: Space.large)
        spec.hint.map { stack.addArrangedSubview(Label($0, Typeface.body, Palette.secondaryText)) }
        if spec.tabs.count > 1 {
            let own = TabStrip(spec.tabs.map(\.title), name: spec.title) { [weak self] in self?.show($0) }
            strip = own
            stack.addArrangedSubview(own)
        }
        // 탭을 바꿔도 단추가 움직이지 않게 가장 큰 장에 맞춘다.
        let pages = NSView()
        for form in forms {
            form.translatesAutoresizingMaskIntoConstraints = false
            pages.addSubview(form)
            NSLayoutConstraint.activate([
                form.topAnchor.constraint(equalTo: pages.topAnchor), form.leadingAnchor.constraint(equalTo: pages.leadingAnchor),
                form.trailingAnchor.constraint(equalTo: pages.trailingAnchor), form.bottomAnchor.constraint(lessThanOrEqualTo: pages.bottomAnchor),
            ])
        }
        let shrink = pages.heightAnchor.constraint(equalToConstant: 0)
        shrink.priority = .init(1)
        shrink.isActive = true
        stack.addArrangedSubview(pages)
        if let preview = spec.preview {
            let own = PreviewView(preview, model: model)
            stack.addArrangedSubview(own)
            own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }
        problem.preferredMaxLayoutWidth = spec.width
        // 거듭 누르는 단추가 말이 뜰 때마다 포인터 밑에서 밀려나지 않게 자리를 비워 둔다.
        problem.isHidden = !spec.staysOpen
        stack.addArrangedSubview(problem)
        let foot = row(extras + [spacer(), cancel, confirm])
        stack.addArrangedSubview(foot)
        foot.widthAnchor.constraint(equalToConstant: spec.width).isActive = true
        stack.pin(to: self, insets: NSEdgeInsets(top: Self.margin, left: Self.margin, bottom: Self.margin, right: Self.margin))
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel(spec.title)
        model.onMessage = { [weak self] in self?.explain() }
        show(0)
        model.watch { [weak self] in
            self?.nameButtons()
            self?.linkStops()
        }
        setFrameSize(fittingSize)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    var form: FormView { forms[strip?.selected ?? 0] }
    var tabCount: Int { forms.count }
    func select(_ index: Int) { strip?.select(index) }

    private func show(_ index: Int) {
        model.tab = index
        for (position, form) in forms.enumerated() { form.isHidden = position != index }
        nameButtons()
        linkStops()
    }

    /// Tab 하나로 탭 띠, 칸, 단추를 모두 돌고 처음으로 돌아온다.
    private func linkStops() {
        let all = stops
        for (index, view) in all.enumerated() { view.nextKeyView = all[(index + 1) % all.count] }
    }

    var stops: [NSView] { ([strip].compactMap { $0 } as [NSView]) + form.stops + extras.filter { !$0.isHidden } + [cancel, confirm] }
    /// 열자마자 고칠 수 있게 첫 칸에 초점을 둔다.
    var firstStop: NSView { form.stops.first { ($0 as? NSControl)?.isEnabled ?? true } ?? confirm }

    private func nameButtons() {
        func name(_ button: PushButton, _ title: String) {
            guard button.title != title else { return }
            button.title = title
            button.invalidateIntrinsicContentSize()
        }
        spec.confirmTitle.map { name(confirm, $0(model)) }
        for (button, extra) in zip(extras, spec.extras) {
            name(button, extra.title(model))
            button.isHidden = !extra.isShown(model)
        }
    }

    /// 실패의 이유나 한 일을 단추 위에 보인다. 대화상자는 닫지 않는다.
    private func explain() {
        let text = model.problem ?? model.note
        problem.stringValue = text ?? (spec.staysOpen ? " " : "")
        problem.textColor = model.problem == nil ? Palette.text : Palette.danger
        problem.isHidden = text == nil && !spec.staysOpen
        window?.setContentSize(fittingSize)
        Announcer.say(text, from: self)
    }
}

@MainActor
private final class PreviewView: NSView {
    private let preview: DialogSpec.Preview
    private let model: FormModel

    init(_ preview: DialogSpec.Preview, model: FormModel) {
        (self.preview, self.model) = (preview, model)
        super.init(frame: .zero)
        fixed(height: preview.height)
        model.watch { [weak self] in self?.needsDisplay = true }
        setAccessibilityElement(true)
        setAccessibilityRole(.image)
        setAccessibilityLabel("미리보기")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        // 종이 위의 모습이므로 어두운 화면에서도 희다.
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control)
        NSColor.white.setFill()
        shape.fill()
        NSGraphicsContext.saveGraphicsState()
        shape.addClip()
        preview.draw(model, bounds.insetBy(dx: 14, dy: 10))
        NSGraphicsContext.restoreGraphicsState()
        Palette.fieldBorder.setStroke()
        shape.stroke()
    }
}
