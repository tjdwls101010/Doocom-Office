import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    /// 세 탭은 서로 다른 명령이다. 확인하면 보이는 탭의 것만 한다.
    static func numbering(_ state: DocumentState) -> DialogSpec {
        DialogSpec(
            title: "글머리표 및 문단 번호", width: 452,
            tabs: [
                .init("글머리표", .listBullet, [.init(nil, [[.custom(bullets)]]), .init(nil, [[.text("character", "다른 글머리표", placeholder: "한 글자", width: 64), .number("level", "수준", .count, 1...10)]])]),
                .init("문단 번호", .listNumber, [
                    .init(nil, [[.custom(numbers)]]),
                    .init("번호", [[.number("start", "시작 번호", .count, 1...65535), .number("level", "수준", .count, 1...10)], [.check("restart", "앞 번호에 잇지 않고 새로 시작")]]),
                ]),
                .init("개요", .listOutline, [
                    .init(nil, [[.note("개요로 만든 문단은 왼쪽 사이드바의 개요에 모입니다. 번호의 모양은 구역의 개요 번호를 따릅니다.")]]),
                    .init("수준", [[.number("level", "수준", .count, 1...10)]]),
                ]),
            ],
            extras: [.init(title: "글머리표·번호 없애기") { _, owner in
                try owner.runThrowing(EngineCall(.listRemove))
                return true
            }],
            steps: { model in
                let command: EngineName = [.listBullet, .listNumber, .listOutline][model.tab]
                if command == .listBullet, let sign = model.scope(.engine(command))["character"]?.string, sign.count != 1 { throw DialogProblem("글머리표는 한 글자로 넣어 주세요") }
                return [(command, model.arguments(.engine(command)) ?? [:])]
            }
        )
    }

    private static func bullets(_ scope: FormScope) -> NSView {
        let signs = [("●", "검은 동그라미"), ("○", "흰 동그라미"), ("■", "검은 네모"), ("□", "흰 네모"), ("◆", "검은 마름모"), ("◇", "흰 마름모"), ("▶", "검은 화살"), ("▷", "흰 화살"), ("★", "별"), ("☞", "손가락"), ("✓", "표시"), ("※", "참고표"), ("-", "붙임표"), ("•", "가운뎃점"), ("❖", "네 마름모"), ("◎", "겹동그라미")]
        let grid = PickGrid("글머리표", columns: 8, cell: CGSize(width: 50, height: 46), signs.map { sign, name in
            PickGrid.Option(value: sign, name: name) { rect, color in
                let text = NSAttributedString(string: sign, attributes: [.font: NSFont.systemFont(ofSize: 18), .foregroundColor: color])
                text.draw(at: NSPoint(x: rect.midX - text.size().width / 2, y: rect.midY - text.size().height / 2))
            }
        }) { scope.set("character", .string($0)) }
        scope.model.watch { [weak grid] in grid?.show(scope["character"]?.string) }
        return grid
    }

    /// 번호 목록의 모양 하나: 수준마다의 꼴과 번호의 종류. `^1`은 1수준의 번호가 들어갈 자리다.
    private static let numberSets: [[(format: String, number: String, sample: String)]] = [
        [("^1.", "digit", "1."), ("^2.", "hangul_syllable", "가."), ("^3)", "digit", "1)")],
        [("^1)", "digit", "1)"), ("^2)", "hangul_syllable", "가)"), ("^3", "circled_digit", "①")],
        [("^1", "circled_digit", "①"), ("^2", "circled_hangul_syllable", "㉮"), ("^3", "circled_latin_small", "ⓐ")],
        [("^1.", "roman_capital", "I."), ("^2.", "latin_capital", "A."), ("^3.", "digit", "1.")],
        [("^1.", "digit", "1."), ("^1.^2", "digit", "1.1"), ("^1.^2.^3", "digit", "1.1.1")],
        [("^1.", "hangul_syllable", "가."), ("^2)", "digit", "1)"), ("^3)", "hangul_syllable", "가)")],
        [("(^1)", "digit", "(1)"), ("(^2)", "hangul_syllable", "(가)"), ("(^3)", "latin_small", "(a)")],
        [("제^1장", "digit", "제1장"), ("제^2절", "digit", "제1절"), ("^3.", "digit", "1.")],
    ]

    /// 세 수준의 번호가 어떻게 보일지를 그린 칸들
    private static func numbers(_ scope: FormScope) -> NSView {
        func levels(_ set: [(format: String, number: String, sample: String)]) -> [JSONValue] { set.map { ["format": .string($0.format), "number": .string($0.number)] } }
        let grid = PickGrid("번호 모양", columns: 4, cell: CGSize(width: 108, height: 70), numberSets.enumerated().map { index, set in
            PickGrid.Option(value: "\(index)", name: set.map(\.sample).joined(separator: ", ")) { rect, color in
                for (level, own) in set.enumerated() {
                    let y = rect.minY + 10 + CGFloat(level) * 18
                    let x = rect.minX + 10 + CGFloat(level) * 9
                    let label = NSAttributedString(string: own.sample, attributes: [.font: Typeface.label, .foregroundColor: color])
                    label.draw(at: NSPoint(x: x, y: y))
                    Palette.fieldBorder.setFill()
                    CGRect(x: x + label.size().width + 5, y: y + 6, width: max(8, rect.maxX - 12 - x - label.size().width - 5), height: 2).fill()
                }
            }
        }) { Int($0).map { scope.set("levels", .array(levels(numberSets[$0]))) } }
        scope.model.watch { [weak grid] in
            // 네 번째 수준부터는 견주지 않는다. 고를 때 보이는 것이 세 수준이다.
            let now = scope["levels"]?.array.map { Array($0.prefix(3)) }
            grid?.show(numberSets.firstIndex { levels($0) == now }.map(String.init))
        }
        return grid
    }
}
