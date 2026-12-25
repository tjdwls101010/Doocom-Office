import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    /// 고른 스타일과 새 이름은 화면만 쓰는 값이다. 무엇을 할지는 누른 단추가 정한다.
    static func styles(_ state: DocumentState) -> DialogSpec {
        let chosen = { (model: FormModel) throws -> JSONValue in
            guard let name = model.scope(.local)["style"] else { throw DialogProblem("스타일을 골라 주세요") }
            return name
        }
        return DialogSpec(
            title: "스타일", width: 520,
            tabs: [.init("", .local, [.init(nil, [[.custom { StyleList($0, styles: state.styles) }]])])],
            confirm: "입히기",
            extras: [
                // 단추는 아래가 아니라 이름 칸의 옆에 있다.
                .init(title: "지금 모양으로 만들기", act: { model, owner in
                    let name = model.scope(.local).string("new_name").trimmingCharacters(in: .whitespaces)
                    guard !name.isEmpty else { throw DialogProblem("새 스타일의 이름을 넣어 주세요") }
                    try owner.runThrowing(EngineCall(.styleCreate) { ["name": .string(name), "like": .string($0.place.to)] })
                    return .closes
                }, isShown: { _ in false }),
                .init(title: "지금 모양으로 고치기") { model, owner in
                    let style = try chosen(model)
                    try owner.runThrowing(EngineCall(.styleEdit) { ["style": style, "like": .string($0.place.to)] })
                    return .closes
                },
                .init(title: "지우기") { model, owner in
                    try owner.runThrowing(EngineCall(.styleDelete, with: ["style": try chosen(model)]))
                    return .closes
                },
            ],
            steps: { [(.styleApply, ["style": try chosen($0)])] },
            usual: state.style.map { [.local: ["style": .string($0)]] } ?? [:]
        )
    }
}

/// 대화상자 안에서 바로잡을 수 있는 잘못
struct DialogProblem: LocalizedError {
    let reason: String
    init(_ reason: String) { self.reason = reason }
    var errorDescription: String? { reason }
}

/// 스타일의 목록과 고른 것의 모습
@MainActor
final class StyleList: NSStackView {
    init(_ scope: FormScope, styles: [StyleInfo]) {
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.vertical, .leading, Space.medium)
        let list = PickGrid("스타일", columns: 1, cell: CGSize(width: 210, height: Height.control), gap: Space.tiny, styles.map { info in
            PickGrid.Option(value: info.name, name: info.name) { rect, color in
                let mark = info.kind == "character" ? "가" : "¶"
                (mark as NSString).draw(at: NSPoint(x: rect.minX + 9, y: rect.minY + 5), withAttributes: [.font: Typeface.label, .foregroundColor: Palette.secondaryText])
                let style = NSMutableParagraphStyle()
                style.lineBreakMode = .byTruncatingTail
                (info.name as NSString).draw(in: CGRect(x: rect.minX + 28, y: rect.minY + 4, width: rect.width - 36, height: 16), withAttributes: [.font: Typeface.body, .foregroundColor: color, .paragraphStyle: style])
            }
        }) { scope.set("style", .string($0)) }
        list.onOpen = { [weak model = scope.model] in model?.press(.confirm) }
        list.show(scope["style"]?.string)
        let scroll = NSScrollView()
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (list, true, false, true)
        list.frame.size = list.intrinsicContentSize
        scroll.fixed(width: 228, height: 208)
        // 스타일이 많아도 지금 것이 보이는 곳에서 연다. 배치하기 전이라 크기를 먼저 준다.
        scroll.setFrameSize(NSSize(width: 228, height: 208))
        list.revealChosen()
        let detail = StyleDetail(scope: scope, styles: styles).fixed(width: 280, height: 208)
        let make: @MainActor @Sendable () -> Void = { [weak model = scope.model] in model?.press(.extra(0)) }
        let button = PushButton("지금 모양으로 만들기", act: make)
        let name = TextBox("새 스타일의 이름", placeholder: "새 스타일의 이름", width: 520 - 40 - button.intrinsicContentSize.width - Space.small) { scope.set("new_name", .string($0)) }
        // 이름을 치고 누르는 Return은 그 이름으로 만들라는 뜻이다. 고른 스타일을 입히면 지금 모양이 바뀐다.
        name.onKey = {
            guard $0 == #selector(NSResponder.insertNewline(_:)) else { return false }
            make()
            return true
        }
        addArrangedSubview(row([scroll, detail], spacing: Space.medium, align: .top))
        addArrangedSubview(row([name, button], spacing: Space.small))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }
}

@MainActor
private final class StyleDetail: NSView {
    private let scope: FormScope
    private let styles: [StyleInfo]

    init(scope: FormScope, styles: [StyleInfo]) {
        (self.scope, self.styles) = (scope, styles)
        super.init(frame: .zero)
        scope.model.watch { [weak self] in self?.needsDisplay = true }
        setAccessibilityElement(true)
        setAccessibilityRole(.image)
        setAccessibilityLabel("고른 스타일의 미리보기")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control)
        NSColor.white.setFill()
        shape.fill()
        Palette.fieldBorder.setStroke()
        shape.stroke()
        guard let info = styles.first(where: { $0.name == scope.string("style") }) else { return }
        let size = min(info.points * 1.3, 30)
        let look = scope.model.fonts.look(info.font ?? "", for: "가", bold: info.bold, size: size)
        ("가나다 ABC 123" as NSString).draw(in: bounds.insetBy(dx: 14, dy: 16), withAttributes: look.merging([.foregroundColor: NSColor(hex: info.color) ?? .black]) { $1 })
        // 종이 위라 화면의 글자색을 쓰지 않는다.
        let gray = NSColor(white: 0.40, alpha: 1)
        let facts = [info.kind == "character" ? "글자 스타일" : "문단 스타일", info.font ?? "", Measure.text(info.points, .point) + (info.bold ? ", 진하게" : "")]
        for (index, fact) in facts.enumerated() { (fact as NSString).draw(at: NSPoint(x: 14, y: bounds.maxY - 64 + CGFloat(index) * 17), withAttributes: [.font: Typeface.label, .foregroundColor: gray]) }
    }
}
