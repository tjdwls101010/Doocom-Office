import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    /// 모양까지 조건으로 삼는 찾아 바꾸기. 글만 바꾸는 것은 사이드바의 찾기에 있다. 본문의 결과를 보며 쓰도록 옆에 떠 있고, 떠 있는 동안에도 본문을 고칠 수 있다.
    static let replace = DialogSpec(
        title: "모양으로 찾아 바꾸기", width: 500,
        tabs: [
            .init("글", .local, [
                .init(nil, [[.text("find.text", "찾을 말")], [.text("replace", "바꿀 말")]]),
                .init("조건", [[.check("find.match_case", "대소문자 구별"), .check("find.whole_word", "온전한 낱말만"), .check("find.regex", "정규식")], [.check("selected_only", "고른 곳에서만")]]),
            ]),
            .init("모양", .local, [
                .init("이 모양인 것만 찾기", [
                    [.font("find.char.font", "글꼴", empty: "아무 글꼴", width: 220)], [.length("find.char.size", "크기", .point, 1...4096), .color("find.char.color", "글자 색")],
                    [.check("find.char.bold", "진하게"), .check("find.char.italic", "기울임")],
                ]),
                .init("이 모양으로 바꾸기", [
                    [.font("set.font", "글꼴", empty: "그대로", width: 220)], [.length("set.size", "크기", .point, 1...4096), .color("set.color", "글자 색")],
                    [.check("set.bold", "진하게"), .check("set.italic", "기울임"), .presence("set.underline", "밑줄", on: ["kind": "solid", "place": "below"])],
                ]),
            ]),
        ],
        confirm: "다음 찾기", cancel: "닫기",
        extras: [.init(naming: { replacement($0).titles.every }) { .stays(try replacement($0).all(in: $1)) }, .init(naming: { replacement($0).titles.one }) { .stays(try replacement($0).one(in: $1)) }],
        act: { try replacement($0).next(in: $1) }, staysOpen: true, floats: true
    )

    private static func replacement(_ model: FormModel) -> Replacement {
        let own = model.scope(.local)
        return Replacement(find: own["find"] ?? [:], text: own.string("replace"), set: own["set"], isInSelection: own.bool("selected_only"))
    }

    static func goTo(_ state: DocumentState, bookmarks: [String]) -> DialogSpec {
        DialogSpec(
            title: "찾아가기", width: 300,
            tabs: [.init("", .local, [.init(nil, [[.choice("bookmark", "책갈피", [("", bookmarks.isEmpty ? "책갈피가 없습니다" : "고르지 않음")] + bookmarks.map { ($0, $0) }, if: { _ in !bookmarks.isEmpty })], [.number("page", "쪽", .count, 1...Double(max(1, state.engine.pages)), if: { $0.string("bookmark").isEmpty }), .fact("모두") { "\($0.state.engine.pages)쪽" }]])])],
            confirm: "가기",
            act: { model, owner in
                let own = model.scope(.local)
                if own.string("bookmark").isEmpty { owner.go(toPage: Int(own.number("page", 1)) - 1) } else { owner.go(toBookmark: own.string("bookmark")) }
            },
            usual: [.local: ["bookmark": "", "page": .number(Double(state.engine.page))]]
        )
    }

    /// 클립보드의 것을 어떤 모양으로 붙일지 고른다.
    static let pasteSpecial = DialogSpec(
        title: "골라 붙이기", width: 320,
        tabs: [.init("", .local, [.init(nil, [[.choice("look", "붙일 모양", ClipboardBridge.Look.allCases.map { ($0.rawValue, $0.title) })]])])],
        confirm: "붙이기",
        act: { model, owner in ClipboardBridge.Look(rawValue: model.scope(.local).string("look")).map(owner.pageView.paste) },
        usual: [.local: ["look": "match"]]
    )

    static let characters = DialogSpec(
        title: "문자표", width: 446,
        tabs: [.init("", .textInsert, [.init(nil, [[.custom { CharacterMap($0) }]])])],
        confirm: "넣기",
        steps: { model in
            guard let params = model.arguments(.engine(.textInsert)), params["text"] != "" else { throw DialogProblem("넣을 글자를 골라 주세요") }
            return [(.textInsert, params)]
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
        chosen = TextBox("넣을 글자", placeholder: "넣을 글자", width: 446 - 72 - Space.small) { scope.set("text", .string($0)) }
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.vertical, .leading, Space.medium)
        let kinds = ChoiceField("갈래", Self.groups.enumerated().map { .init("\($0.offset)", $0.element.name) }) { [weak self] in self?.show(Int($0) ?? 0) }
        kinds.show("0")
        grid = PickGrid("글자", columns: 13, cell: CGSize(width: 28, height: 28), gap: Space.tiny, []) { [weak self] in self?.picked = $0 }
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
