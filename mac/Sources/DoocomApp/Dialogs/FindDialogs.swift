import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let replace = DialogSpec(
        title: "찾아 바꾸기", width: 480,
        tabs: [
            .init("글", .replace, [
                .init(nil, [[.text("query", "찾을 말")], [.text("replacement", "바꿀 말")]]),
                .init("조건", [[.check("match_case", "대소문자 구별"), .check("whole_word", "온전한 낱말만"), .check("regex", "정규식")], [.check("selection_only", "고른 곳에서만")]]),
            ]),
            .init("모양", .replace, [
                .init("이 모양인 것만 찾기", [[Field(key: "find_font", label: "글꼴", kind: .font(empty: "아무 글꼴"), width: 220)], [.number("find_size_pt", "크기", .point, 1...4096), .color("find_color", "글자 색", allowsNone: true)], [.check("find_bold", "진하게"), .check("find_italic", "기울임"), .check("find_underline", "밑줄")]]),
                .init("이 모양으로 바꾸기", [[Field(key: "replace_font", label: "글꼴", kind: .font(empty: "그대로"), width: 220)], [.number("replace_size_pt", "크기", .point, 1...4096), .color("replace_color", "글자 색", allowsNone: true)], [.check("replace_bold", "진하게"), .check("replace_italic", "기울임"), .check("replace_underline", "밑줄")]]),
            ]),
        ],
        confirm: "모두 바꾸기",
        extras: [
            .init(title: "다음 찾기") { model, owner in
                try step(model, owner)
                return false
            },
            .init(title: "바꾸고 다음") { model, owner in
                let range = owner.session.paragraphSelection
                if range.length > 0 { try owner.runThrowing(EngineCall(.replace, with: params(model, all: false))) }
                try step(model, owner)
                return false
            },
        ],
        submit: .custom { model, owner in try owner.runThrowing(EngineCall(.replace, on: .document, with: params(model, all: true))) }
    )

    private static func params(_ model: FormModel, all: Bool) -> [String: JSONValue] {
        (model.calls.first?.1 ?? [:]).merging(["all": .bool(all)]) { $1 }
    }

    /// 커서 뒤의 첫 것으로 간다. 뒤에 없으면 처음으로 돌아간다.
    private static func step(_ model: FormModel, _ owner: DocumentWindowController) throws {
        let query = model.scope(.replace)
        guard !query.string("query").isEmpty else { throw DialogProblem("찾을 말을 넣어 주세요") }
        let matches = owner.find(FindQuery(text: query.string("query"), matchesCase: query.bool("match_case"), wholeWord: query.bool("whole_word"), usesPattern: query.bool("regex")))
        guard let first = matches.first else { throw DialogProblem("“\(query.string("query"))”을(를) 찾지 못했습니다") }
        let current = matches.firstIndex { $0.from == owner.session.place?.from }
        let next = current.map { matches[($0 + 1) % matches.count] } ?? first
        owner.go(to: next.from, next.to)
    }

    /// 엔진의 명령을 부르지 않는 대화상자다. `.information`은 칸의 값을 담아 둘 자리일 뿐이다.
    static func goTo(_ state: DocumentState) -> DialogSpec {
        DialogSpec(
            title: "찾아가기", width: 300,
            tabs: [.init("", .information, [.init(nil, [[.number("page", "쪽", .count, 1...Double(max(1, state.engine.pages))), .fact("모두") { "\($0.state.engine.pages)쪽" }]])])],
            confirm: "가기",
            submit: .custom { model, owner in owner.go(toPage: Int(model.scope(.information).number("page", 1)) - 1) },
            usual: ["page": .number(Double(state.engine.page))]
        )
    }

    static let characters = DialogSpec(
        title: "문자표", width: 446,
        tabs: [.init("", .textInsert, [.init(nil, [[.custom { CharacterMap($0) }]])])],
        confirm: "넣기",
        submit: .custom { model, owner in
            let text = model.scope(.textInsert).string("text")
            guard !text.isEmpty else { throw DialogProblem("넣을 글자를 골라 주세요") }
            try owner.runThrowing(EngineCall(.textInsert, on: .caret, with: ["text": .string(text)]))
        }
    )
}

/// 특수 문자를 갈래별로 보여 준다. 여러 글자를 이어 골라 한 번에 넣을 수 있다.
@MainActor
final class CharacterMap: NSStackView {
    /// 갈래마다의 유니코드 범위. 사무 문서에서 자주 쓰는 것이 앞에 온다.
    private static let groups: [(name: String, text: String)] = [
        ("자주 쓰는 기호", "·…‥※§¶†‡★☆○●◎◇◆□■△▲▽▼→←↑↓↔〓◁◀▷▶♤♠♡♥♧♣⊙◈▣◐◑▒▤▥▨▧▦▩♨☏☎☜☞¿¡№℡™®©ªº"),
        ("괄호와 따옴표", "‘’“”〔〕〈〉《》「」『』【】（）［］｛｝〖〗"),
        ("원 숫자", span(0x2460...0x2473) + span(0x24EA...0x24EA) + span(0x3251...0x325F) + span(0x2776...0x277F)),
        ("원 글자", span(0x3260...0x327B) + span(0x3200...0x321C) + span(0x24D0...0x24E9) + span(0x249C...0x24B5)),
        ("로마 숫자", span(0x2160...0x216B) + span(0x2170...0x217B)), ("단위", "㎕㎖㎗ℓ㎘㏄㎣㎤㎥㎦㎙㎚㎛㎜㎝㎞㎟㎠㎡㎢㏊㎍㎎㎏㏏㎈㎉㏈㎧㎨㎰㎱㎲㎳㎴㎵㎶㎷㎸㎹㎀㎁㎂㎃㎄㎺㎻㎼㎽㎾㎿㎐㎑㎒㎓㎔Ω㏀㏁㎊㎋㎌㏖㏅㎭㎮㎯㏛㎩㎪㎫㎬㏝㏐㏓㏃㏉㏜㏆℃℉Å￠￡￥￦€"),
        ("수학 기호", "±×÷≠≤≥∞∴♂♀∠⊥⌒∂∇≡≒≪≫√∽∝∵∫∬∈∋⊆⊇⊂⊃∪∩∧∨￢⇒⇔∀∃∮∑∏＋－＜＝＞"), ("그리스 글자", span(0x391...0x3A1) + span(0x3A3...0x3A9) + span(0x3B1...0x3C1) + span(0x3C3...0x3C9)),
        ("선", span(0x2500...0x254B)), ("일본 글자", span(0x3041...0x3093) + span(0x30A1...0x30F6)),
    ]

    private static func span(_ range: ClosedRange<UInt32>) -> String { String(String.UnicodeScalarView(range.compactMap(Unicode.Scalar.init))) }

    private let scope: FormScope
    private let chosen: TextBox
    private let scroll = NSScrollView()
    private var grid: PickGrid!
    private var picked = ""

    init(_ scope: FormScope) {
        self.scope = scope
        chosen = TextBox("넣을 글자", placeholder: "넣을 글자", width: 300) { scope.set("text", .string($0)) }
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.vertical, .leading, Space.medium)
        let kinds = ChoiceField("갈래", Self.groups.enumerated().map { .init("\($0.offset)", $0.element.name) }) { [weak self] in self?.show(Int($0) ?? 0) }
        kinds.show("0")
        grid = PickGrid("글자", columns: 13, cell: CGSize(width: 30, height: 30), gap: 3, []) { [weak self] in self?.picked = $0 }
        grid.onOpen = { [weak self] in self?.add() }
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (grid, true, false, true)
        scroll.fixed(width: 446, height: 228)
        let add = PushButton("더하기") { [weak self] in self?.add() }
        addArrangedSubview(row([Label("갈래", Typeface.body, Palette.secondaryText), kinds]))
        addArrangedSubview(scroll)
        addArrangedSubview(row([chosen, add]))
        show(0)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private func show(_ index: Int) {
        grid.replace(Self.groups[index].text.map { character in
            let name = character.unicodeScalars.first?.properties.name ?? String(character)
            return PickGrid.Option(value: String(character), name: name) { rect, color in
                let text = NSAttributedString(string: String(character), attributes: [.font: NSFont.systemFont(ofSize: 16), .foregroundColor: color])
                text.draw(at: NSPoint(x: rect.midX - text.size().width / 2, y: rect.midY - text.size().height / 2))
            }
        })
        grid.frame.size = grid.intrinsicContentSize
        scroll.contentView.scroll(to: .zero)
    }

    private func add() {
        chosen.text += picked
        scope.set("text", .string(chosen.text))
    }
}
