import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let insertPicture = DialogSpec(
        title: "그림 넣기", width: 420,
        tabs: [.init("", .pictureInsert, [
            .init(nil, [[.custom { PictureChooser($0) }]]),
            .init("넣는 방법", [[.check("treat_as_char", "글자처럼 취급")], [.check("fit", "본문 폭보다 크면 줄여 넣기")], [.check("caption", "파일 이름을 캡션으로 넣기")]]),
        ])],
        confirm: "넣기",
        submit: .custom { model, owner in
            guard !model.scope(.pictureInsert).string("path").isEmpty else { throw DialogProblem("넣을 그림을 골라 주세요") }
            try owner.runThrowing(EngineCall(.pictureInsert, on: .caret, with: model.calls.first?.1 ?? [:]))
        },
        usual: ["treat_as_char": true, "fit": true, "caption": false]
    )

    /// 그림·도형·표가 함께 쓰는 배치
    static let placement: [DialogSpec.Section] = [
        .init("본문과의 배치", [
            [.check("treat_as_char", "글자처럼 취급")],
            [Field(key: "wrap", label: "글과의 관계", kind: .icons([
                .init("square", "어울림", .symbol("text.justify")), .init("top-and-bottom", "자리 차지", .symbol("rectangle.split.1x2")),
                .init("in-front", "글 앞으로", .symbol("square.2.stack.3d.top.filled")), .init("behind", "글 뒤로", .symbol("square.2.stack.3d.bottom.filled")),
            ]), enabled: { !$0.bool("treat_as_char") })],
        ]),
        .init("자리", [
            [.choice("horizontal_base", "가로 기준", [("paper", "종이"), ("page", "쪽"), ("column", "단"), ("paragraph", "문단")], if: { !$0.bool("treat_as_char") }), .choice("horizontal_align", "정렬", [("left", "왼쪽"), ("center", "가운데"), ("right", "오른쪽")], if: { !$0.bool("treat_as_char") })],
            [.number("x_mm", "가로로", .millimeter, -1000...1000, if: { !$0.bool("treat_as_char") })],
            [.choice("vertical_base", "세로 기준", [("paper", "종이"), ("page", "쪽"), ("paragraph", "문단")], if: { !$0.bool("treat_as_char") }), .choice("vertical_align", "정렬", [("top", "위"), ("center", "가운데"), ("bottom", "아래")], if: { !$0.bool("treat_as_char") })],
            [.number("y_mm", "세로로", .millimeter, -1000...1000, if: { !$0.bool("treat_as_char") })],
            [.check("allow_overlap", "다른 개체와 겹쳐도 됨", if: { !$0.bool("treat_as_char") }), .check("keep_in_page", "쪽 밖으로 나가지 않게", if: { !$0.bool("treat_as_char") })],
        ]),
        .init("바깥 여백", [
            [.number("margin_left_mm", "왼쪽", .millimeter, 0...100, step: 0.5), .number("margin_right_mm", "오른쪽", .millimeter, 0...100, step: 0.5)],
            [.number("margin_top_mm", "위", .millimeter, 0...100, step: 0.5), .number("margin_bottom_mm", "아래", .millimeter, 0...100, step: 0.5)],
        ]),
    ]

    static func object(_ state: DocumentState) -> DialogSpec {
        let isPicture = state.context.object?.kind == "picture"
        let picture = DialogSpec.Tab("그림", .objectProperties, [
            .init("자르기", [
                [.number("crop_left_mm", "왼쪽", .millimeter, 0...1000, step: 0.5), .number("crop_right_mm", "오른쪽", .millimeter, 0...1000, step: 0.5)],
                [.number("crop_top_mm", "위", .millimeter, 0...1000, step: 0.5), .number("crop_bottom_mm", "아래", .millimeter, 0...1000, step: 0.5)],
            ]),
            .init("밝기", [
                [.number("brightness", "밝기", .percent, -100...100, step: 5), .number("contrast", "대비", .percent, -100...100, step: 5)],
                [.number("opacity", "불투명도", .percent, 0...100, step: 5), .choice("effect", "색", [("none", "그대로"), ("gray", "회색조"), ("black-white", "흑백")])],
            ]),
        ])
        let shape = DialogSpec.Tab("선과 채우기", .objectProperties, [
            .init("선", [[.choice("line_kind", "종류", [("none", "없음")] + lineKinds), .number("line_width_mm", "굵기", .millimeter, 0...50, step: 0.1)], [.color("line_color", "색")]]),
            .init("채우기", [[.color("fill", "면 색", allowsNone: true), .number("opacity", "불투명도", .percent, 0...100, step: 5)]]),
        ])
        return DialogSpec(
            title: isPicture ? "그림 속성" : "도형 속성", width: 460,
            tabs: [
                .init("기본", .objectProperties, [
                    .init("크기", [[.number("width_mm", "너비", .millimeter, 0.1...2000), .number("height_mm", "높이", .millimeter, 0.1...2000)], [.check("lock_ratio", "가로세로 비율 지키기"), .check("lock_size", "크기 고정")]]),
                    .init("돌리기", [[.number("rotation", "각도", .count, -360...360, step: 15), .check("flip_x", "좌우 대칭"), .check("flip_y", "상하 대칭")]]),
                    .init("설명", [[.text("description", "대체 글", placeholder: "그림을 볼 수 없는 사람에게 읽어 줄 말")]]),
                ]),
                .init("배치", .objectProperties, placement),
                isPicture ? picture : shape,
                .init("캡션", .objectProperties, [.init(nil, [[.choice("caption_side", "자리", [("none", "없음"), ("bottom", "아래"), ("top", "위"), ("left", "왼쪽"), ("right", "오른쪽")])], [.number("caption_gap_mm", "그림과의 간격", .millimeter, 0...100, step: 0.5)]])]),
            ],
            submit: .engine(.object)
        )
    }
}

/// 파일을 고르고 그 그림을 보여 준다. 파일을 끌어다 놓아도 된다.
@MainActor
final class PictureChooser: NSView {
    private let scope: FormScope
    private var picture: NSImage?

    init(_ scope: FormScope) {
        self.scope = scope
        super.init(frame: .zero)
        let button = PushButton("파일 고르기…") { [weak self] in self?.open() }
        fixed(width: 420, height: 172)
        button.translatesAutoresizingMaskIntoConstraints = false
        addSubview(button)
        NSLayoutConstraint.activate([button.centerXAnchor.constraint(equalTo: centerXAnchor), button.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -12)])
        registerForDraggedTypes([.fileURL])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 1, dy: 1), xRadius: Radius.card, yRadius: Radius.card)
        Palette.hover.setFill()
        shape.fill()
        let area = CGRect(x: 16, y: 12, width: bounds.width - 32, height: 112)
        if let picture, picture.size.width > 0 {
            let scale = min(area.width / picture.size.width, area.height / picture.size.height, 1)
            let size = CGSize(width: picture.size.width * scale, height: picture.size.height * scale)
            picture.draw(in: CGRect(x: area.midX - size.width / 2, y: area.midY - size.height / 2, width: size.width, height: size.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        } else {
            Palette.fieldBorder.setStroke()
            shape.setLineDash([5, 4], count: 2, phase: 0)
            shape.stroke()
            let text = NSAttributedString(string: "그림 파일을 여기에 끌어다 놓거나 아래에서 고르세요", attributes: [.font: Typeface.body, .foregroundColor: Palette.secondaryText])
            text.draw(at: NSPoint(x: bounds.midX - text.size().width / 2, y: 62))
        }
    }

    private func open() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        if panel.runModal() == .OK { panel.url.map(use) }
    }

    func use(_ url: URL) {
        guard let image = NSImage(contentsOf: url) else { return NSSound.beep() }
        picture = image
        scope.set("path", .string(url.path))
        needsDisplay = true
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { .copy }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        guard let url = NSURL(from: sender.draggingPasteboard) as URL? else { return false }
        use(url)
        return true
    }
}
