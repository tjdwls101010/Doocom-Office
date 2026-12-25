import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static func replace(_ state: DocumentState) -> DialogSpec {
        DialogSpec(
            title: "찾아 바꾸기", width: 500,
            tabs: [
                .init("글", .local, [
                    .init(nil, [[.text("find.text", "찾을 말")], [.text("replace", "바꿀 말")]]),
                    .init("조건", [[.check("find.match_case", "대소문자 구별"), .check("find.whole_word", "온전한 낱말만"), .check("find.regex", "정규식")], [.check("selected_only", "고른 곳에서만", if: { _ in state.hasSelection })]]),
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
            extras: [
                .init(naming: { erases($0) && (try? query($0)) != nil ? "모두 지우기" : "모두 바꾸기" }) { model, owner in
                    var params = try arguments(model)
                    let own = model.scope(.local)
                    if own.bool("selected_only") {
                        // 고른 곳의 주소는 창을 열었을 때의 것이라, 문서를 고친 뒤에는 다른 글을 가리킬 수 있다. 다음 찾기로 고른 것이 옮겨 갔으면 화면에 보이는 곳과 다르다.
                        guard !own.bool(edited), owner.session.place == model.state.place else { throw DialogProblem("고른 곳이 이미 바뀌었습니다. 창을 닫고 새로 고른 다음 여세요") }
                        (params["from"], params["to"]) = (.string(model.state.place.from), .string(model.state.place.to))
                    }
                    return .stays(try change(params, model, owner))
                },
                .init(naming: { erases($0) && (try? query($0)) != nil ? "지우고 다음" : "바꾸고 다음" }) { model, owner in
                    try refuseInSelection(model)
                    let place = owner.session.place
                    // 지금 고른 것이 찾은 곳일 때만 바꾼다. 아니면 먼저 찾아 보여 준다.
                    let isFound = try owner.session.find(query(model)).contains { $0.from == place?.from && $0.to == place?.to }
                    if let place, isFound { try change(try arguments(model).merging(["from": .string(place.from), "to": .string(place.to)]) { $1 }, model, owner) }
                    do { try step(model, owner) } catch let problem as DialogProblem {
                        guard isFound else { throw problem }
                        return .stays("마지막 곳까지 \(erases(model) ? "지웠습니다" : "바꿨습니다")")
                    }
                    return .stays()
                },
            ],
            act: { model, owner in
                try refuseInSelection(model)
                try step(model, owner)
            }, staysOpen: true
        )
    }

    /// 하나씩 찾으면 고른 것이 찾은 곳으로 옮겨 가므로 어디까지가 고른 곳인지 보이지 않는다. 말없이 밖을 바꾸는 대신 까닭을 말한다.
    private static func refuseInSelection(_ model: FormModel) throws {
        if model.scope(.local).bool("selected_only") { throw DialogProblem("“고른 곳에서만”은 모두 바꾸기에 쓰입니다. 하나씩 찾으려면 끄세요") }
    }

    /// 이 창을 연 뒤에 문서를 고쳤다는 표시. 명령에는 보내지 않는다.
    private static let edited = "edited"

    @discardableResult
    private static func change(_ params: [String: JSONValue], _ model: FormModel, _ owner: DocumentWindowController) throws -> String? {
        let said = try owner.runThrowing(EngineCall(.textReplace, with: params))
        model.scope(.local).set(edited, true)
        return said
    }

    /// 바꿀 말도 모양도 없으면 찾은 말을 지우는 것이다.
    private static func erases(_ model: FormModel) -> Bool { model.scope(.local).string("replace").isEmpty && model.scope(.local)["set"] == nil }

    /// 찾을 것. 말도 모양도 적지 않았으면 찾을 수 없다.
    private static func query(_ model: FormModel) throws -> JSONValue {
        let own = model.scope(.local)["find"] ?? [:]
        guard own["text"]?.string?.isEmpty == false || own["char"] != nil else { throw DialogProblem("찾을 말이나 모양을 넣어 주세요") }
        return own
    }

    /// 바꿀 말의 칸이 비었으면 글은 두고 모양만 바꾼다. 쳤다가 지운 빈칸도 같다.
    private static func arguments(_ model: FormModel) throws -> [String: JSONValue] {
        let own = model.scope(.local)
        var params = ["find": try query(model)]
        params["set"] = own["set"]
        let typed = own.string("replace")
        params["replace"] = !typed.isEmpty || erases(model) ? .string(typed) : nil
        return params
    }

    /// 커서 뒤의 첫 것으로 간다. 뒤에 없으면 처음으로 돌아간다.
    private static func step(_ model: FormModel, _ owner: DocumentWindowController) throws {
        guard try owner.session.findNext(query(model)) else { throw DialogProblem("맞는 곳을 찾지 못했습니다") }
        owner.pageView.refresh()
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
