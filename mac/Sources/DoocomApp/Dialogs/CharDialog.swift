import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let charShape = DialogSpec(
        title: "글자 모양", width: 480,
        tabs: [
            .init("기본", .charShape, [
                .init("글꼴", [
                    [.number("size_pt", "크기", .point, 1...4096), .language],
                    [Field(key: "font", label: "글꼴", kind: .font(empty: "여러 글꼴"), isPerLanguage: true, width: 260)],
                ]),
                .init("폭과 자리", [
                    [.perLanguage("ratio", "장평", 50...200), .perLanguage("spacing", "자간", -50...50)],
                    [.perLanguage("relative_size", "상대 크기", 10...250), .perLanguage("offset", "글자 위치", -100...100)],
                ]),
                .init("속성", [
                    [.check("bold", "진하게"), .check("italic", "기울임"), .check("underline", "밑줄"), .check("strike", "취소선")],
                    [.check("outline", "외곽선"), .check("shadow", "그림자"), .choice("script", "첨자", [("none", "없음"), ("super", "위 첨자"), ("sub", "아래 첨자")])],
                    [.color("color", "글자 색"), .color("shade", "음영 색", allowsNone: true)],
                ]),
            ]),
            .init("확장", .charShape, [
                .init("줄", [
                    [.choice("underline_position", "밑줄 자리", [("bottom", "아래"), ("top", "위")], if: { $0.bool("underline") }), .choice("underline_kind", "모양", lineKinds, if: { $0.bool("underline") })],
                    [.color("underline_color", "밑줄 색", if: { $0.bool("underline") })],
                    [.choice("strike_kind", "취소선 모양", lineKinds, if: { $0.bool("strike") }), .color("strike_color", "색", if: { $0.bool("strike") })],
                ]),
                .init("그림자", [
                    [.choice("shadow_kind", "종류", [("drop", "비연속"), ("continuous", "연속")], if: { $0.bool("shadow") }), .color("shadow_color", "색", if: { $0.bool("shadow") })],
                    [.number("shadow_x", "가로", .percent, -100...100, if: { $0.bool("shadow") }), .number("shadow_y", "세로", .percent, -100...100, if: { $0.bool("shadow") })],
                ]),
                .init("그 밖에", [
                    [.choice("relief", "양각·음각", [("none", "없음"), ("emboss", "양각"), ("engrave", "음각")]), .choice("emphasis", "강조점", [("none", "없음"), ("dot", "• 위에 점"), ("circle", "○ 동그라미"), ("caron", "ˇ 갈매기"), ("tilde", "˜ 물결"), ("middle-dot", "· 가운뎃점"), ("colon", ": 쌍점")])],
                    [.check("font_space", "빈칸을 글꼴에 맞추기"), .check("kerning", "커닝")],
                ]),
            ]),
        ],
        preview: .init(height: 72, draw: CharPreview.draw)
    )
}

/// 글자 모양의 미리보기. 언어마다의 글꼴·장평·자간을 따로 입힌다.
@MainActor
enum CharPreview {
    private static let samples = [("hangul", "한글 "), ("latin", "Hangul "), ("hanja", "漢字 "), ("symbol", "※ "), ("latin", "2026")]

    static func draw(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.charShape)
        let shown = scope.string("shade", "none")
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
        let number = { (key: String, usual: Double) in scope.value(key, language: language)?.number ?? usual }
        var size = scope.number("size_pt", 10) * number("relative_size", 100) / 100
        var offset = size * number("offset", 0) / 100
        if scope.string("script") == "super" { (size, offset) = (size * 0.6, offset + size * 0.45) }
        if scope.string("script") == "sub" { (size, offset) = (size * 0.6, offset - size * 0.12) }
        var traits: NSFontTraitMask = []
        if scope.bool("bold") { traits.insert(.boldFontMask) }
        if scope.bool("italic") { traits.insert(.italicFontMask) }
        let name = scope.value("font", language: language)?.string ?? ""
        let font = NSFontManager.shared.font(withFamily: name, traits: traits, weight: 5, size: size) ?? .systemFont(ofSize: size, weight: scope.bool("bold") ? .bold : .regular)
        let color = NSColor(hex: scope.string("color", "#000000")) ?? .black
        var look: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color, .kern: size * number("spacing", 0) / 100]
        // 한글 글꼴에는 기울인 글자가 없어 한글처럼 비스듬히 민다.
        if scope.bool("italic"), !NSFontManager.shared.traits(of: font).contains(.italicFontMask) { look[.obliqueness] = 0.2 }
        if scope.bool("underline") { look[.underlineStyle] = NSUnderlineStyle.single.rawValue; look[.underlineColor] = NSColor(hex: scope.string("underline_color")) ?? color }
        if scope.bool("strike") { look[.strikethroughStyle] = NSUnderlineStyle.single.rawValue; look[.strikethroughColor] = NSColor(hex: scope.string("strike_color")) ?? color }
        if scope.bool("outline") { look[.strokeWidth] = 3 }
        if scope.bool("shadow") {
            let shadow = NSShadow()
            shadow.shadowColor = NSColor(hex: scope.string("shadow_color")) ?? NSColor(white: 0.7, alpha: 1)
            shadow.shadowOffset = NSSize(width: size * scope.number("shadow_x", 10) / 100, height: -size * scope.number("shadow_y", 10) / 100)
            look[.shadow] = shadow
        }
        return (NSAttributedString(string: text, attributes: look), number("ratio", 100) / 100, offset)
    }
}
