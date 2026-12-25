import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let charShape = DialogSpec(
        title: "글자 모양", width: 480,
        tabs: [
            .init("기본", .charFormat, [
                .init("글꼴", [
                    [.length("set.size", "크기", .point, 1...4096), .language],
                    [.font("set.font", "글꼴", empty: "여러 글꼴", isPerLanguage: true, width: 260)],
                ]),
                .init("폭과 자리", [
                    [.perLanguage("set.ratio", "장평", 50...200), .perLanguage("set.spacing", "자간", -50...50)],
                    [.perLanguage("set.relative_size", "상대 크기", 10...250), .perLanguage("set.offset", "글자 위치", -100...100)],
                ]),
                .init("속성", [
                    [.check("set.bold", "진하게"), .check("set.italic", "기울임"), .presence("set.underline", "밑줄", on: ["kind": "solid", "place": "below"]), .presence("set.strike", "취소선", on: ["kind": "solid"])],
                    [.presence("set.shadow", "그림자", on: ["x": 10, "y": 10]), .choice("set.script", "첨자", [("none", "없음"), ("superscript", "위 첨자"), ("subscript", "아래 첨자")])],
                    [.color("set.color", "글자 색"), .color("set.shade", "음영 색", allowsNone: true)],
                ]),
            ]),
            .init("확장", .charFormat, [
                .init("줄", [
                    [.choice("set.underline.place", "밑줄 자리", [("below", "아래"), ("center", "가운데"), ("above", "위")], if: { $0.isOn("set.underline") }), .choice("set.underline.kind", "모양", lineKinds, if: { $0.isOn("set.underline") })],
                    [.color("set.underline.color", "밑줄 색", if: { $0.isOn("set.underline") })],
                    [.choice("set.strike.kind", "취소선", lineKinds, if: { $0.isOn("set.strike") }), .color("set.strike.color", "색", if: { $0.isOn("set.strike") })],
                ]),
                .init("그림자", [
                    [.number("set.shadow.x", "가로", .percent, -48...48, if: { $0.isOn("set.shadow") }), .number("set.shadow.y", "세로", .percent, -48...48, if: { $0.isOn("set.shadow") })],
                    [.color("set.shadow.color", "색", if: { $0.isOn("set.shadow") }), .check("set.shadow.continuous", "글자에서 이어지게", if: { $0.isOn("set.shadow") })],
                ]),
                .init("그 밖에", [
                    [.choice("set.outline", "외곽선", [("none", "없음"), ("solid", "실선"), ("dot", "점선"), ("thick", "굵은 실선"), ("dash", "파선"), ("dash_dot", "일점쇄선"), ("dash_dot_dot", "이점쇄선")]),
                     .choice("set.relief", "양각·음각", [("none", "없음"), ("raised", "양각"), ("sunken", "음각")])],
                    [emphasis],
                    [.check("set.font_space", "빈칸을 글꼴에 맞추기"), .check("set.kerning", "커닝")],
                ]),
            ]),
        ],
        preview: .init(height: 72, draw: CharPreview.draw)
    )

    /// 강조점은 문서에 번호로 적힌다. 번호의 모양은 공식 명세(HWP 5.0)의 글자 모양 표에 있다.
    private static let emphasis = Field(path: "set.emphasis", label: "강조점", kind: .choice(
        ["없음", "검정 동그라미", "흰 동그라미", "ˇ", "˜", "・", ":"].enumerated().map { (.number(Double($0.offset)), $0.element) } + (7...12).map { (.number(Double($0)), "강조점 \($0)") }
    ))
}

/// 글자 모양의 미리보기. 언어마다의 글꼴·장평·자간을 따로 입힌다.
@MainActor
enum CharPreview {
    private static let samples = [("hangul", "한글 "), ("latin", "Hangul "), ("hanja", "漢字 "), ("symbol", "※ "), ("latin", "2026")]

    static func draw(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.engine(.charFormat))
        let shown = scope.string("set.shade", "none")
        let pieces = samples.map { piece(scope, $0.0, $0.1) }
        let width = pieces.reduce(0) { $0 + $1.text.size().width * $1.ratio }
        // 큰 글자는 칸에 들어갈 만큼 줄여 보인다.
        let scale = min(1, rect.width / max(width, 1), rect.height / max(pieces.map { $0.text.size().height }.max() ?? 1, 1))
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        context.saveGState()
        context.translateBy(x: rect.midX - width * scale / 2, y: rect.midY)
        context.scaleBy(x: scale, y: scale)
        let height = pieces.map { $0.text.size().height }.max() ?? 0
        if let shade = NSColor(hex: shown) { shade.setFill(); CGRect(x: 0, y: -height / 2, width: width, height: height).fill() }
        for piece in pieces {
            context.saveGState()
            context.scaleBy(x: piece.ratio, y: 1)
            piece.text.draw(at: NSPoint(x: 0, y: height / 2 - piece.text.size().height - piece.offset))
            context.restoreGState()
            context.translateBy(x: piece.text.size().width * piece.ratio, y: 0)
        }
        context.restoreGState()
    }

    private static func piece(_ scope: FormScope, _ language: String, _ text: String) -> (text: NSAttributedString, ratio: CGFloat, offset: CGFloat) {
        let number = { (key: String, usual: Double) in (scope.value("set.\(key)", language: language) ?? scope.value("set.\(key)", language: "hangul"))?.number ?? usual }
        var size = scope.points("set.size", 10) * number("relative_size", 100) / 100
        // 양수면 내려간다.
        var offset = -size * number("offset", 0) / 100
        if scope.string("set.script") == "superscript" { (size, offset) = (size * 0.6, offset + size * 0.45) }
        if scope.string("set.script") == "subscript" { (size, offset) = (size * 0.6, offset - size * 0.12) }
        var traits: NSFontTraitMask = []
        if scope.bool("set.bold") { traits.insert(.boldFontMask) }
        if scope.bool("set.italic") { traits.insert(.italicFontMask) }
        let name = scope.value("set.font", language: language)?.string ?? ""
        let font = NSFontManager.shared.font(withFamily: name, traits: traits, weight: 5, size: size) ?? .systemFont(ofSize: size, weight: scope.bool("set.bold") ? .bold : .regular)
        let color = NSColor(hex: scope.string("set.color", "#000000")) ?? .black
        var look: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color, .kern: size * number("spacing", 0) / 100]
        // 한글 글꼴에는 기울인 글자가 없어 한글처럼 비스듬히 민다.
        if scope.bool("set.italic"), !NSFontManager.shared.traits(of: font).contains(.italicFontMask) { look[.obliqueness] = 0.2 }
        if scope.isOn("set.underline") { look[.underlineStyle] = NSUnderlineStyle.single.rawValue; look[.underlineColor] = NSColor(hex: scope.string("set.underline.color")) ?? color }
        if scope.isOn("set.strike") { look[.strikethroughStyle] = NSUnderlineStyle.single.rawValue; look[.strikethroughColor] = NSColor(hex: scope.string("set.strike.color")) ?? color }
        if scope.isOn("set.outline") { look[.strokeWidth] = 3 }
        if scope.isOn("set.shadow") {
            let shadow = NSShadow()
            shadow.shadowColor = NSColor(hex: scope.string("set.shadow.color")) ?? NSColor(white: 0.7, alpha: 1)
            shadow.shadowOffset = NSSize(width: size * scope.number("set.shadow.x", 10) / 100, height: -size * scope.number("set.shadow.y", 10) / 100)
            look[.shadow] = shadow
        }
        return (NSAttributedString(string: text, attributes: look), number("ratio", 100) / 100, offset)
    }
}
