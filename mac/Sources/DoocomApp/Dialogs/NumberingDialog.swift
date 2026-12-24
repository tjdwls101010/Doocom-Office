import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let numbering = DialogSpec(
        title: "글머리표 및 문단 번호", width: 452,
        tabs: [
            .init("글머리표", .paraNumbering, [.init(nil, [[.custom(bullets)]]), .init(nil, [[.text("bullet", "다른 글머리표", placeholder: "한 글자", width: 64)]])]),
            .init("문단 번호", .paraNumbering, [
                .init(nil, [[.custom { levels($0, "number", [["1.", "가.", "1)"], ["1)", "가)", "①"], ["①", "㉮", "ⓐ"], ["I.", "A.", "1."], ["1.", "1.1", "1.1.1"], ["가.", "1)", "가)"], ["(1)", "(가)", "(a)"], ["제1장", "제1절", "1."]]) }]]),
                .init("번호", [[.number("start", "시작 번호", .count, 1...9999), .number("level", "수준", .count, 1...7)], [.check("continue", "앞 번호에 이어서")]]),
            ]),
            .init("개요", .paraNumbering, [
                .init(nil, [[.custom { levels($0, "outline", [["1.", "가.", "1)"], ["I.", "1.", "가."], ["1.", "1.1", "1.1.1"], ["제1장", "제1절", "제1항"]]) }]]),
                .init("수준", [[.number("level", "수준", .count, 1...7)]]),
            ]),
        ]
    )

    private static func bullets(_ scope: FormScope) -> NSView {
        let signs = [("none", "없음"), ("●", "검은 동그라미"), ("○", "흰 동그라미"), ("■", "검은 네모"), ("□", "흰 네모"), ("◆", "검은 마름모"), ("◇", "흰 마름모"), ("▶", "검은 화살"), ("▷", "흰 화살"), ("★", "별"), ("☞", "손가락"), ("✓", "표시"), ("※", "참고표"), ("-", "붙임표"), ("•", "가운뎃점"), ("❖", "네 마름모")]
        let grid = PickGrid("글머리표", columns: 8, cell: CGSize(width: 50, height: 46), signs.map { sign, name in
            PickGrid.Option(value: sign, name: name) { rect, color in
                let text = NSAttributedString(string: sign == "none" ? "없음" : sign, attributes: [.font: sign == "none" ? Typeface.body : NSFont.systemFont(ofSize: 18), .foregroundColor: color])
                text.draw(at: NSPoint(x: rect.midX - text.size().width / 2, y: rect.midY - text.size().height / 2))
            }
        }) { sign in
            scope.set("kind", .string(sign == "none" ? "none" : "bullet"))
            if sign != "none" { scope.set("bullet", .string(sign)) }
        }
        scope.model.watch { [weak grid] in grid?.show(scope.string("kind") == "bullet" ? scope.string("bullet") : scope.string("kind") == "none" ? "none" : nil) }
        return grid
    }

    /// 세 수준의 번호가 어떻게 보일지를 그린 칸들
    private static func levels(_ scope: FormScope, _ kind: String, _ sets: [[String]]) -> NSView {
        let grid = PickGrid("번호 모양", columns: 4, cell: CGSize(width: 108, height: 70), sets.map { set in
            PickGrid.Option(value: set.joined(separator: "|"), name: set.joined(separator: ", ")) { rect, color in
                for (index, text) in set.enumerated() {
                    let y = rect.minY + 10 + CGFloat(index) * 18
                    let x = rect.minX + 10 + CGFloat(index) * 9
                    let label = NSAttributedString(string: text, attributes: [.font: Typeface.label, .foregroundColor: color])
                    label.draw(at: NSPoint(x: x, y: y))
                    Palette.fieldBorder.setFill()
                    CGRect(x: x + label.size().width + 5, y: y + 6, width: max(8, rect.maxX - 12 - x - label.size().width - 5), height: 2).fill()
                }
            }
        }) {
            scope.set("kind", .string(kind))
            scope.set("format", .array($0.split(separator: "|").map { .string(String($0)) }))
        }
        scope.model.watch { [weak grid] in
            grid?.show(scope.string("kind") == kind ? scope.values.values["format"]?.array?.compactMap(\.string).joined(separator: "|") : nil)
        }
        return grid
    }
}
