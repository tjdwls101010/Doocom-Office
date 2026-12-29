import AppKit

/// 단위가 붙은 숫자 칸. ↑↓와 오른쪽 화살표로 한 걸음씩 바꾸고, 다른 단위로 쳐도 읽는다.
@MainActor
public final class NumberField: FieldBox, NSTextFieldDelegate {
    public let unit: MeasureUnit
    public var range: ClosedRange<Double>
    public let step: Double
    /// 글자 단위로 친 길이를 바꿀 때 쓸 글자의 크기
    public var em: Double = 10
    /// 읽을 수 없거나 범위를 넘은 것을 쳤을 때
    public enum Refusal {
        /// 까닭을 보일 곳이 없다. 넘친 수는 가까운 끝으로 맞추고, 읽을 수 없으면 앞의 값으로 되돌린다.
        case clamps
        /// 앞의 값으로 되돌리고 까닭을 말한다. 칸의 이름 뒤에 붙여 읽는 말이고, 고쳐 넣으면 `nil`을 준다.
        case tells(@MainActor (String?) -> Void)
    }
    private let refusal: Refusal
    private var wasRefused = false
    private let presets: [Double]
    /// 고를 값 대신 펼칠 것. 지금 값을 고를 수 없는 화면에서 쓴다.
    public var otherMenu: (@MainActor () -> NSMenu?)?
    /// 칸 안 왼쪽에 적는 이름
    private let label: String?
    private let field = InnerField()
    private let change: @MainActor (Double) -> Void
    /// 화살표가 시작할 값. 값이 섞였거나 모를 때 쓴다.
    private let usual: Double
    /// 화살표를 눌렀을 때 값 하나를 정하는 대신 지금 값에 더한다. 섞인 값이 저마다의 차이를 지킨다. 더할 수 없으면 거짓을 준다.
    public var adjust: (@MainActor (Double) -> Bool)?
    /// 섞인 값에서 화살표가 저마다의 값을 옮기는가. 아니면 모두에 같은 값이 들어간다.
    public var movesEach = false
    /// 섞인 값에서 화살표가 시작할 값. 없으면 `usual`이다.
    public var startsFrom: (@MainActor () -> Double?)?
    /// Return으로 넣거나 Esc로 그만둔 뒤에 할 일. 있으면 이 칸이 두 키를 받고, 없으면 대화상자의 단추가 받는다.
    public var onFinish: (@MainActor () -> Void)?
    /// 치다가 잠깐 쉬면 칸을 떠나지 않아도 그 수를 보낸다. 글은 친 그대로 두고, 읽을 수 없거나 넘친 수는 아직 치는 중으로 본다.
    public var triesWhileTyping = false
    /// 치는 도중에 수를 보냈으면, 치기 전의 값. 섞였던 것이면 안이 비어 있다.
    private var beforeTrying: Double??
    /// 비었으면 값이 섞였거나 모르는 것이다.
    public private(set) var value: Double?
    /// 칸이 스스로 적은 글. 사용자가 고쳤는지는 이것과 견주어 안다.
    private var shown = ""

    /// `presets`가 있으면 화살표 대신 고를 값을 펼친다. `refusal`은 빠뜨리면 말없이 고치는 칸이 되므로 늘 적는다.
    public init(
        _ name: String, unit: MeasureUnit, range: ClosedRange<Double>, step: Double = 1, presets: [Double] = [], label: String? = nil, width: CGFloat = 76, usual: Double? = nil, refusal: Refusal,
        change: @escaping @MainActor (Double) -> Void
    ) {
        (self.unit, self.range, self.step, self.presets, self.label, self.refusal, self.change) = (unit, range, step, presets, label, refusal, change)
        self.usual = min(max(usual ?? 0, range.lowerBound), range.upperBound)
        super.init(frame: .zero)
        fixWidth(width)
        field.delegate = self
        field.setAccessibilityLabel(name)
        field.setAccessibilityHelp("위아래 화살표로 \(Measure.text(step, unit))씩, ⇧와 함께 누르면 다섯 배씩 바꿉니다")
        addSubview(field)
        toolTip = name
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public var input: NSTextField { field }

    public func show(_ value: Double?) {
        // 치는 중인 글은 덮지 않는다.
        guard field.currentEditor() == nil || field.stringValue == shown else { return }
        self.value = value
        write(value.map { Measure.text($0, unit) } ?? "")
    }

    private func write(_ text: String) {
        shown = text
        if field.stringValue != text { field.stringValue = text }
    }

    override func enabledChanged() { field.isEnabled = isEnabled }

    private var arrows: CGRect { CGRect(x: bounds.maxX - 17, y: 0, width: 17, height: bounds.height) }

    public override func layout() {
        super.layout()
        let left = label.map { ($0 as NSString).size(withAttributes: [.font: Typeface.label]).width.rounded(.up) + 8 } ?? 5
        field.frame = CGRect(x: left, y: (bounds.height - 16) / 2, width: bounds.width - left - Self.grip, height: 16)
    }

    public override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        let color = isEnabled ? Palette.secondaryText : Palette.disabledText
        if let label { (label as NSString).draw(at: NSPoint(x: 8, y: 5), withAttributes: [.font: Typeface.label, .foregroundColor: color]) }
        if presets.isEmpty {
            Chevron.draw(at: NSPoint(x: arrows.midX, y: 8), color: color, up: true)
            Chevron.draw(at: NSPoint(x: arrows.midX, y: 16), color: color)
        } else {
            Chevron.draw(at: NSPoint(x: arrows.midX, y: arrows.midY), color: color)
        }
    }

    public override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        guard isEnabled, point.x >= bounds.maxX - Self.grip else { return }
        guard presets.isEmpty else { return openPresets() }
        let step = (point.y < bounds.midY ? 1 : -1) * (event.modifierFlags.contains(.shift) ? Self.leap : 1)
        held = (step, 0, typed)
        grow()
    }

    /// 누르고 있는 화살표: 한 번에 가는 걸음, 지금까지 간 걸음, 누르기 전에 고쳐 친 수
    private var held: (step: Double, steps: Double, from: Double?)?

    /// 누르고 있는 동안 수만 보이고, 놓을 때 한 번 보낸다. 걸음마다 보내면 되돌리기도 걸음마다 눌러야 한다.
    @objc private func grow() {
        guard var own = held else { return }
        let isFirst = own.steps == 0
        // 끝에 닿으면 더 세지 않는다. 섞인 값은 끝을 모르므로 한 번에 갈 만큼만 간다.
        let from = own.from ?? value
        let next = own.steps + own.step
        let isPast = from.map { !range.contains($0 + own.steps * step) } ?? (abs(next) > 100)
        if isFirst || !isPast { own.steps = next }
        held = own
        if let from { write(Measure.text(min(max(from + own.steps * step, range.lowerBound), range.upperBound), unit)) } else {
            // 저마다의 값에서 옮기는 칸에서만 옮길 만큼을 보인다. 나머지는 하나의 값이 들어가므로 그 값을 보인다.
            write(movesEach ? (own.steps > 0 ? "+" : "") + Measure.text(own.steps * step, unit) : Measure.text(min(max((startsFrom?() ?? usual) + own.steps * step, range.lowerBound), range.upperBound), unit))
        }
        perform(#selector(grow), with: nil, afterDelay: isFirst ? 0.4 : 0.07, inModes: [.common])
    }

    public override func mouseUp(with event: NSEvent) {
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(grow), object: nil)
        guard let own = held else { return }
        held = nil
        move(own.steps, from: own.from)
    }

    /// 누르고 있는 동안 칸이 사라지면 놓았다는 사건이 오지 않는다.
    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window == nil else { return }
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(grow), object: nil)
        held = nil
    }

    /// 화살표를 누를 수 있는 폭. 그림보다 넓게 잡는다.
    private static let grip: CGFloat = 22

    private func openPresets() {
        if let own = otherMenu?() { return _ = own.popUp(positioning: nil, at: NSPoint(x: 0, y: bounds.maxY + 2), in: self) }
        let menu = NSMenu()
        for preset in presets {
            let item = NSMenuItem(title: Measure.text(preset, unit), action: #selector(pick(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = preset
            item.state = preset == value ? .on : .off
            menu.addItem(item)
        }
        let current = menu.items.first { $0.state == .on }
        menu.popUp(positioning: current, at: NSPoint(x: 0, y: current == nil ? bounds.maxY + 2 : 0), in: self)
    }

    /// ⇧를 누르고 화살표를 누르면 가는 걸음 수
    private static let leap: Double = 5

    @objc private func pick(_ item: NSMenuItem) { (item.representedObject as? Double).map(set) }

    private func set(_ value: Double) {
        let value = min(max(value, range.lowerBound), range.upperBound)
        self.value = value
        write(Measure.text(value, unit))
        change(value)
    }

    /// 고쳐 치고 아직 넣지 않은 수
    private var typed: Double? { field.stringValue == shown ? nil : Measure.parse(field.stringValue, in: unit, em: em) }

    private func move(_ steps: Double) { move(steps, from: typed) }

    /// 고쳐 친 수가 있으면 거기서 센다.
    private func move(_ steps: Double, from typed: Double?) {
        let by = steps * step
        if let typed { return set(typed + by) }
        if adjust?(by) == true { return }
        set((value ?? usual) + by)
    }

    /// `window`에서 숫자를 치던 중이면 지금 그 값을 받는다. 도구의 단추는 초점을 가져가지 않아, 그대로 두면 단추가 한 일의 뒤에 엉뚱한 곳에 들어간다. 넣을 수 없는 글이라 알리고 되돌렸으면 거짓이다.
    @discardableResult
    public static func commitTyping(in window: NSWindow?) -> Bool { typing(in: window)?.commit() ?? true }

    /// 치던 수를 넣지 않고 칸을 앞의 값으로 되돌린다.
    public static func dropTyping(in window: NSWindow?) { typing(in: window).map { $0.write($0.shown) } }

    /// 치고 아직 넣지 않은 수가 있는 칸
    public static func typing(in window: NSWindow?) -> NumberField? {
        let field = (window?.firstResponder as? NSTextView)?.delegate as? NSTextField
        guard let own = field?.delegate as? NumberField, own.field.stringValue != own.shown else { return nil }
        return own
    }

    /// 읽을 수 없는 글이면 알리고 앞의 값으로 되돌리고 거짓을 준다.
    @discardableResult
    private func commit() -> Bool {
        if restoreIfUntouched() { return accept() }
        beforeTrying = nil
        // 보이는 글은 값을 반올림한 것이라, 손대지 않은 칸을 다시 읽으면 값이 조금 바뀐다.
        guard field.stringValue != shown else { return accept() }
        guard let typed = Measure.parse(field.stringValue, in: unit, em: em) else {
            let isEmpty = field.stringValue.isEmpty
            write(value.map { Measure.text($0, unit) } ?? "")
            return isEmpty ? accept() : refuse("에는 숫자를 입력하세요(예: \(Measure.text(value ?? min(max(0, range.lowerBound), range.upperBound), unit)))")
        }
        if case .tells = refusal, !range.contains(typed) {
            write(value.map { Measure.text($0, unit) } ?? "")
            return refuse("에는 \(Measure.text(range.lowerBound, unit))부터 \(Measure.text(range.upperBound, unit))까지 입력할 수 있습니다")
        }
        accept()
        set(typed)
        return true
    }

    private func refuse(_ reason: String) -> Bool {
        NSSound.beep()
        guard case .tells(let tell) = refusal else { return false }
        wasRefused = true
        tell(reason)
        return false
    }

    /// 이 칸이 말한 까닭만 거둔다. 다른 칸을 Tab으로 지나가는 것만으로는 지워지지 않는다.
    @discardableResult
    private func accept() -> Bool {
        guard wasRefused, case .tells(let tell) = refusal else { return true }
        wasRefused = false
        tell(nil)
        return true
    }

    public func controlTextDidEndEditing(_ notification: Notification) {
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(tryTyped), object: nil)
        commit()
    }

    public func controlTextDidChange(_ notification: Notification) {
        guard triesWhileTyping else { return }
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(tryTyped), object: nil)
        perform(#selector(tryTyped), with: nil, afterDelay: 0.4, inModes: [.common])
    }

    /// 치던 수를 칸은 두고 보낸다.
    @objc public func tryTyped() {
        if restoreIfUntouched() { return }
        guard field.stringValue != shown, let typed = Measure.parse(field.stringValue, in: unit, em: em), range.contains(typed), typed != value else { return }
        if beforeTrying == nil { beforeTrying = .some(value) }
        value = typed
        change(typed)
    }

    /// 보냈던 수를 지우고 처음의 글로 돌려놓았으면 처음의 값을 다시 보낸다. 글만 견주면 손대지 않은 것으로 보여, 칸에는 10이 보이는데 보낸 24가 남는다.
    private func restoreIfUntouched() -> Bool {
        guard field.stringValue == shown, let before = beforeTrying else { return false }
        beforeTrying = nil
        guard let before else { return false }
        value = before
        change(before)
        return true
    }

    public func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.moveUp(_:)): move(1)
        case #selector(NSResponder.moveDown(_:)): move(-1)
        case #selector(NSResponder.moveUpAndModifySelection(_:)): move(Self.leap)
        case #selector(NSResponder.moveDownAndModifySelection(_:)): move(-Self.leap)
        case #selector(NSResponder.insertNewline(_:)):
            guard let onFinish else { return false }
            commit()
            onFinish()
        case #selector(NSResponder.cancelOperation(_:)):
            guard let onFinish else { return false }
            write(value.map { Measure.text($0, unit) } ?? "")
            onFinish()
        default: return false
        }
        return true
    }
}
