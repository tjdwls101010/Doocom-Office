import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let insertPicture = DialogSpec(
        title: "그림 넣기", width: 420,
        tabs: [.init("", .pictureInsert, [
            .init(nil, [[.custom { PictureChooser($0) }]]),
            .init("넣는 방법", [[.check("as_character", "글자처럼 취급")], [.check("fit", "본문 폭보다 크면 줄여 넣기")], [.text("caption", "캡션", placeholder: "비워 두면 달지 않습니다")]]),
        ])],
        confirm: "넣기",
        steps: { model in
            var params = model.arguments(.engine(.pictureInsert)) ?? [:]
            guard params["file"] != nil else { throw DialogProblem("넣을 그림을 골라 주세요") }
            if params["caption"] == "" { params["caption"] = nil }
            return [(.pictureInsert, params)]
        },
        usual: [.engine(.pictureInsert): ["as_character": true, "fit": true]]
    )

    /// 그림·도형·표가 함께 쓰는 배치
    static let placement: [DialogSpec.Section] = {
        let floats: Field.Condition = { !$0.bool("set.as_character") }
        return [
            .init("본문과의 배치", [
                [.check("set.as_character", "글자처럼 취급")],
                [.icons("set.wrap", "글과의 관계", [
                    ("square", "어울림", .wrapSquare), ("top_and_bottom", "자리 차지", .wrapTopBottom), ("in_front_of_text", "글 앞으로", .overText), ("behind_text", "글 뒤로", .behindText),
                ], named: true, if: floats)],
            ]),
            .init("자리", [
                [.choice("set.horizontal.from", "가로 기준", [("paper", "종이"), ("page", "쪽"), ("column", "단"), ("paragraph", "문단")], if: floats), .choice("set.horizontal.align", "정렬", alignments("왼쪽", "오른쪽"), if: floats)],
                [.length("set.horizontal.offset", "가로로", .millimeter, -1000...1000, if: floats)],
                [.choice("set.vertical.from", "세로 기준", [("paper", "종이"), ("page", "쪽"), ("paragraph", "문단")], if: floats), .choice("set.vertical.align", "정렬", alignments("위", "아래"), if: floats)],
                [.length("set.vertical.offset", "세로로", .millimeter, -1000...1000, if: floats)],
                [.check("set.allow_overlap", "다른 개체와 겹쳐도 됨", if: floats), .check("set.keep_in_page", "쪽 밖으로 나가지 않게", if: floats)],
            ]),
            .init("바깥 여백", sides("set.margin")),
        ]
    }()

    private static func alignments(_ start: String, _ end: String) -> [(String, String)] { [("start", start), ("center", "가운데"), ("end", end), ("inside", "안쪽"), ("outside", "바깥쪽")] }

    /// 엔진이 답하지 않는 명령(수식과 차트의 크기, 선)의 탭은 두지 않는다.
    static func object(_ state: DocumentState, answers: (EngineName) -> Bool) -> DialogSpec {
        let kind = state.context.object?.kind ?? ""
        let picture = DialogSpec.Tab("그림", .pictureFormat, [
            .init("자르기(원래 크기에서 잰 길이)", [
                [.length("left", "왼쪽", .millimeter, 0...3500, step: 0.5).from(.pictureCrop), .length("right", "오른쪽", .millimeter, 0...3500, step: 0.5).from(.pictureCrop)],
                [.length("top", "위", .millimeter, 0...3500, step: 0.5).from(.pictureCrop), .length("bottom", "아래", .millimeter, 0...3500, step: 0.5).from(.pictureCrop)],
            ]),
            .init("밝기와 색", [
                [.number("set.brightness", "밝기", .percent, -100...100, step: 5), .number("set.contrast", "대비", .percent, -100...100, step: 5)],
                [.number("set.opacity", "불투명도", .percent, 0...100, step: 5), .choice("set.effect", "색", [("original", "그대로"), ("grayscale", "회색조"), ("black_white", "흑백"), ("pattern", "무늬")])],
            ]),
        ])
        let isBox = kind == "text_box"
        let shape = DialogSpec.Tab("선과 채우기", .shapeFormat, [
            .init("선", [[.line("set.line", "종류"), .length("set.line.width", "굵기", .millimeter, 0...50, step: 0.1, if: { $0.isOn("set.line") })], [.color("set.line.color", "색", if: { $0.isOn("set.line") })]]
                + (kind == "line" ? [[.check("set.line.start_arrow", "시작에 화살표", if: { $0.isOn("set.line") }), .check("set.line.end_arrow", "끝에 화살표", if: { $0.isOn("set.line") })]] : [])),
        ] + (kind == "line" ? [] : [.init("채우기", [[.color("set.fill", "면 색", allowsNone: true)] + (kind == "rectangle" || isBox ? [.number("set.roundness", "모서리 둥글게", .percent, 0...50, step: 5)] : [])])])
            + (isBox ? [.init("글상자의 안 여백", sides("set.padding") + [[.choice("set.vertical_alignment", "세로 정렬", [("top", "위"), ("center", "가운데"), ("bottom", "아래")])]])] : []))
        let caption = DialogSpec.Tab("캡션", .objectCaption, [.init(nil, [
            [.custom(captionSide), .length("caption.gap", "개체와의 간격", .millimeter, 0...100, step: 0.5, if: { $0.isOn("caption") })],
            [.text("text", "글", placeholder: "비워 두면 지금 글을 그대로 둡니다", if: { $0.isOn("caption") })], [.note("“\(kind == "equation" ? "수식" : "그림") 1” 같은 번호는 저절로 앞에 붙습니다.")],
        ])])
        return DialogSpec(
            title: ["picture": "그림 속성", "text_box": "글상자 속성", "equation": "수식 속성"][kind] ?? "개체 속성", width: 460,
            tabs: [
                .init("기본", .objectResize, [
                    .init("크기", [[.length("width", "너비", .millimeter, 0.1...2000), .length("height", "높이", .millimeter, 0.1...2000)], [Field.check("lock_ratio", "가로세로 비율 지키기").from(.local)]]),
                    .init("돌리기", [[.number("degrees", "각도", .degree, -360...360, step: 15).from(.objectTurn), .check("flip_horizontal", "좌우 대칭").from(.objectTurn), .check("flip_vertical", "상하 대칭").from(.objectTurn)]]),
                ]),
                .init("배치", .objectFormat, placement), kind == "picture" ? picture : shape, caption,
            ].filter { $0.source.command.map(answers) ?? true },
            steps: { model in
                var steps = model.steps.filter { $0.0 != .objectResize }
                if var size = model.arguments(.engine(.objectResize)) {
                    // 엔진은 한쪽만 받으면 비율을 지킨다. 비율을 풀었으면 나머지 한쪽도 지금 값으로 적어 준다.
                    if !model.scope(.local).bool("lock_ratio") { for side in ["width", "height"] where size[side] == nil { size[side] = model.scope(.engine(.objectResize))[side] } }
                    steps.insert((.objectResize, size), at: 0)
                }
                return steps.compactMap(captioned)
            },
            usual: [.local: ["lock_ratio": true]]
        )
    }

    /// 글을 비워 두면 지금 글을 그대로 둔다고 했으므로, 쳤다가 지운 빈칸은 보내지 않는다. 보내면 있던 글이 지워진다. 캡션을 없애면서 글을 줄 수도 없다.
    private static func captioned(_ step: EngineCall.Step) -> EngineCall.Step? {
        guard step.0 == .objectCaption, step.1["text"] == "" || step.1["caption"] == "none" else { return step }
        var params = step.1
        params["text"] = nil
        return params.keys.contains("caption") ? (step.0, params) : nil
    }

    /// 캡션이 없으면 `"none"`, 있으면 자리와 간격의 묶음이다.
    private static func captionSide(_ scope: FormScope) -> NSView {
        let own = ChoiceField("캡션의 자리", [.init("none", "없음"), .init("bottom", "아래"), .init("top", "위"), .init("left", "왼쪽"), .init("right", "오른쪽")]) {
            $0 == "none" ? scope.set("caption", "none") : scope.set("caption.side", .string($0))
        }
        scope.model.watch { own.show(scope["caption"] == "none" ? "none" : scope["caption.side"]?.string) }
        return row([Label("자리", Typeface.body, Palette.secondaryText), own])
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
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 1, dy: 1), xRadius: Radius.control, yRadius: Radius.control)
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
        scope.set("file", .string(url.path))
        needsDisplay = true
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { .copy }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        guard let url = NSURL(from: sender.draggingPasteboard) as URL? else { return false }
        use(url)
        return true
    }
}
