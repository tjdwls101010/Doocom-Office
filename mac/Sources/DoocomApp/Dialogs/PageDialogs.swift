import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    /// 이름난 용지의 크기(mm). ISO 216과 JIS P 0138, 미국 용지의 규격이다.
    private static let papers: [(key: String, name: String, size: (Double, Double)?)] = [
        ("a4", "A4 (210 × 297 mm)", (210, 297)), ("a3", "A3 (297 × 420 mm)", (297, 420)), ("a5", "A5 (148 × 210 mm)", (148, 210)), ("b4", "B4 (257 × 364 mm)", (257, 364)),
        ("b5", "B5 (182 × 257 mm)", (182, 257)), ("letter", "레터 (215.9 × 279.4 mm)", (215.9, 279.4)), ("legal", "리걸 (215.9 × 355.6 mm)", (215.9, 355.6)), ("custom", "직접 정하기", nil),
    ]

    static let pageSetup = DialogSpec(
        title: "편집 용지", width: 460,
        tabs: [.init("", .pageSetup, [
            .init("용지", [
                [.custom(paperKind)],
                [.number("width_mm", "너비", .millimeter, 10...1500), .number("height_mm", "길이", .millimeter, 10...1500)],
                [.icons("orientation", "방향", [("portrait", "세로", .symbol("rectangle.portrait")), ("landscape", "가로", .symbol("rectangle"))]), .choice("binding", "제본", [("single", "한쪽"), ("facing", "맞쪽"), ("top", "위로")])],
            ]),
            .init("여백", [
                [.number("top_mm", "위쪽", .millimeter, 0...500), .number("bottom_mm", "아래쪽", .millimeter, 0...500)],
                [.number("left_mm", "왼쪽", .millimeter, 0...500), .number("right_mm", "오른쪽", .millimeter, 0...500)],
                [.number("header_mm", "머리말", .millimeter, 0...500), .number("footer_mm", "꼬리말", .millimeter, 0...500)],
                [.number("gutter_mm", "제본 여백", .millimeter, 0...500)],
            ]),
            .init("바꿀 곳", [[.choice("scope", "범위", [("section", "지금 구역"), ("document", "문서 전체"), ("from-here", "여기부터 새 구역으로")])]]),
        ])],
        preview: .init(height: 128, draw: drawPaper)
    )

    private static func paperKind(_ scope: FormScope) -> NSView {
        let own = ChoiceField("용지 종류", papers.map { .init($0.key, $0.name) }) { key in
            guard let size = papers.first(where: { $0.key == key })?.size else { return }
            let isWide = scope.string("orientation") == "landscape"
            scope.set("width_mm", .number(isWide ? size.1 : size.0))
            scope.set("height_mm", .number(isWide ? size.0 : size.1))
        }
        scope.model.watch { [weak own] in
            let (width, height) = (scope.number("width_mm"), scope.number("height_mm"))
            let (short, long) = (min(width, height), max(width, height))
            own?.show(papers.first { paper in paper.size.map { abs($0.0 - short) < 0.6 && abs($0.1 - long) < 0.6 } ?? false }?.key ?? "custom")
        }
        return row([Label("종류", Typeface.body, Palette.secondaryText), own])
    }

    private static func drawPaper(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.pageSetup)
        let (width, height) = (max(1, scope.number("width_mm", 210)), max(1, scope.number("height_mm", 297)))
        let scale = min(rect.height / height, rect.width / width)
        let paper = CGRect(x: rect.midX - width * scale / 2, y: rect.minY, width: width * scale, height: height * scale)
        let (left, right) = (scope.number("left_mm") * scale, scope.number("right_mm") * scale)
        // 본문은 위쪽 여백에 머리말 자리를 더한 곳에서 시작한다.
        let top = (scope.number("top_mm") + scope.number("header_mm")) * scale
        let bottom = (scope.number("bottom_mm") + scope.number("footer_mm")) * scale
        let body = CGRect(x: paper.minX + left, y: paper.minY + top, width: max(0, paper.width - left - right), height: max(0, paper.height - top - bottom))
        NSColor(white: 0.965, alpha: 1).setFill()
        paper.fill()
        NSColor(white: 0.60, alpha: 1).setStroke()
        NSBezierPath(rect: paper.insetBy(dx: 0.5, dy: 0.5)).stroke()
        NSColor(srgbRed: 0.16, green: 0.42, blue: 0.86, alpha: 0.13).setFill()
        body.fill()
        NSColor(white: 0.55, alpha: 1).setFill()
        for y in stride(from: body.minY + 4, to: body.maxY - 3, by: 6) { CGRect(x: body.minX + 3, y: y, width: max(0, body.width - 6), height: 1.5).fill() }
    }

    static let section = DialogSpec(
        title: "구역", width: 440,
        tabs: [.init("", .pageSection, [
            .init("시작 번호", [
                [.choice("start_kind", "구역의 첫 쪽", [("continue", "앞 구역에 이어서"), ("odd", "홀수 쪽에서"), ("even", "짝수 쪽에서"), ("number", "직접 정하기")]), .number("page_start", "쪽", .count, 1...9999, if: { $0.string("start_kind") == "number" })],
                [.number("figure_start", "그림", .count, 0...9999), .number("table_start", "표", .count, 0...9999)],
            ]),
            .init("첫 쪽에서 감추기", [[.check("hide_header", "머리말"), .check("hide_footer", "꼬리말"), .check("hide_page_number", "쪽 번호")], [.check("hide_master", "바탕쪽"), .check("hide_border", "테두리"), .check("hide_fill", "배경")]]),
            .init("그 밖에", [[.check("hide_blank_lines", "각 쪽의 첫머리에 오는 빈 줄 감추기")], [.choice("direction", "글 방향", [("horizontal", "가로쓰기"), ("vertical", "세로쓰기")])], [.number("default_tab_pt", "기본 탭 간격", .point, 1...500)]]),
        ])]
    )

    static let columns = DialogSpec(
        title: "단", width: 440,
        tabs: [.init("", .pageColumns, [
            .init("단", [
                [.number("count", "개수", .count, 1...255), .number("gap_mm", "사이 간격", .millimeter, 0...200, if: { $0.number("count", 1) > 1 })],
                [.choice("kind", "글이 흐르는 법", [("newspaper", "왼쪽 단부터 채우기"), ("balanced", "단의 높이를 고르게"), ("parallel", "단마다 따로")], if: { $0.number("count", 1) > 1 })],
                [.check("equal_width", "단 너비를 같게", if: { $0.number("count", 1) > 1 }), .check("right_to_left", "오른쪽 단부터", if: { $0.number("count", 1) > 1 })],
            ]),
            .init("구분선", [[.choice("line_kind", "종류", [("none", "없음")] + lineKinds, if: { $0.number("count", 1) > 1 }), .color("line_color", "색", if: { $0.string("line_kind", "none") != "none" })]]),
            .init("바꿀 곳", [[.choice("scope", "범위", [("section", "지금 구역"), ("from-here", "여기부터"), ("document", "문서 전체")])]]),
        ])],
        preview: .init(height: 108) { model, rect in
            let scope = model.scope(.pageColumns)
            let count = min(max(1, Int(scope.number("count", 1))), 12)
            let area = CGRect(x: rect.midX - 90, y: rect.minY, width: 180, height: rect.height)
            let gap = count > 1 ? min(scope.number("gap_mm", 8) * 1.2, 150 / Double(count)) : 0
            let width = (area.width - gap * Double(count - 1)) / Double(count)
            for index in 0..<count {
                let x = area.minX + Double(index) * (width + gap)
                NSColor(white: 0.55, alpha: 1).setFill()
                // 마지막 단은 글이 끝나 짧다. 높이를 고르게 하면 모두 같다.
                let last = scope.string("kind") == "balanced" ? 0.72 : index == count - 1 && count > 1 ? 0.45 : 1
                for y in stride(from: area.minY + 2, to: area.minY + area.height * last, by: 7) { CGRect(x: x, y: y, width: width, height: 2.5).fill() }
                if index > 0, scope.string("line_kind", "none") != "none" {
                    (NSColor(hex: scope.string("line_color")) ?? .black).setFill()
                    CGRect(x: x - gap / 2, y: area.minY, width: 1, height: area.height).fill()
                }
            }
        }
    )

    static let headerFooter = DialogSpec(
        title: "머리말·꼬리말", width: 420,
        tabs: [.init("", .headerFooter, [
            .init("만들 것", [
                [.icons("kind", "종류", [("header", "머리말", .symbol("rectangle.topthird.inset.filled")), ("footer", "꼬리말", .symbol("rectangle.bottomthird.inset.filled"))]), .choice("pages", "놓일 쪽", [("both", "모든 쪽"), ("odd", "홀수 쪽"), ("even", "짝수 쪽")])],
                [.choice("preset", "넣을 것", [("none", "빈칸으로 시작"), ("title", "문서 제목"), ("page", "쪽 번호"), ("page-of", "쪽 번호 / 전체 쪽수"), ("date", "오늘 날짜")]), .icons("align", "정렬", [("left", "왼쪽", .symbol("text.alignleft")), ("center", "가운데", .symbol("text.aligncenter")), ("right", "오른쪽", .symbol("text.alignright"))])],
            ]),
            .init(nil, [[.note("만들고 나면 커서가 그 안으로 들어가 바로 고칠 수 있습니다. 본문을 누르면 돌아옵니다.")]]),
        ])],
        confirm: "만들기", submit: .engine(.caret), usual: ["kind": "header", "pages": "both", "preset": "none", "align": "left"]
    )

    static let pageNumber = DialogSpec(
        title: "쪽 번호", width: 420,
        tabs: [.init("", .pageNumber, [
            .init("자리", [[.custom(numberPlace)]]),
            .init("모양", [[.choice("format", "번호", numberFormats), .check("dash", "양옆에 줄표 넣기")], [.number("start", "시작 번호", .count, 1...9999)]]),
        ])],
        submit: .engine(.caret)
    )

    /// 종이의 어디에 번호가 놓일지를 그림으로 고른다.
    private static func numberPlace(_ scope: FormScope) -> NSView {
        let places = [
            ("top-left", "왼쪽 위"), ("top-center", "가운데 위"), ("top-right", "오른쪽 위"), ("outside-top", "바깥쪽 위"), ("none", "없음"),
            ("bottom-left", "왼쪽 아래"), ("bottom-center", "가운데 아래"), ("bottom-right", "오른쪽 아래"), ("outside-bottom", "바깥쪽 아래"), ("inside-bottom", "안쪽 아래"),
        ]
        let grid = PickGrid("쪽 번호의 자리", columns: 5, cell: CGSize(width: 74, height: 82), places.map { key, name in
            PickGrid.Option(value: key, name: name) { rect, color in
                let isPair = key.hasPrefix("outside") || key.hasPrefix("inside")
                let width: CGFloat = isPair ? 25 : 34
                let sheets = isPair ? [CGRect(x: rect.midX - width - 1, y: rect.minY + 9, width: width, height: 44), CGRect(x: rect.midX + 1, y: rect.minY + 9, width: width, height: 44)] : [CGRect(x: rect.midX - width / 2, y: rect.minY + 9, width: width, height: 44)]
                for (index, sheet) in sheets.enumerated() {
                    NSColor.white.setFill(); sheet.fill()
                    Palette.fieldBorder.setStroke(); NSBezierPath(rect: sheet.insetBy(dx: 0.5, dy: 0.5)).stroke()
                    guard key != "none" else { continue }
                    let atLeft = key.hasSuffix("left") || (key.hasPrefix("outside") && index == 0) || (key.hasPrefix("inside") && index == 1)
                    let x = key.hasSuffix("center") ? sheet.midX - 3 : atLeft ? sheet.minX + 4 : sheet.maxX - 10
                    Palette.accent.setFill()
                    NSBezierPath(roundedRect: CGRect(x: x, y: key.contains("top") ? sheet.minY + 4 : sheet.maxY - 8, width: 6, height: 4), xRadius: 1, yRadius: 1).fill()
                }
                let label = NSAttributedString(string: name, attributes: [.font: Typeface.caption, .foregroundColor: color])
                label.draw(at: NSPoint(x: rect.midX - label.size().width / 2, y: rect.maxY - 21))
            }
        }) { scope.set("position", .string($0)) }
        scope.model.watch { [weak grid] in grid?.show(scope.values.string("position")) }
        return grid
    }

    static let noteShape = DialogSpec(title: "각주·미주 모양", width: 470, tabs: [
        noteTab("각주", "footnote", [("each", "단마다 아래"), ("wide", "쪽 전체 폭으로"), ("right", "오른쪽 단에")]),
        noteTab("미주", "endnote", [("document", "문서의 끝"), ("section", "구역의 끝")]),
    ])

    private static func noteTab(_ title: String, _ prefix: String, _ places: [(String, String)]) -> DialogSpec.Tab {
        .init(title, .noteShape, [
            .init("번호", [
                [.choice("\(prefix)_format", "모양", numberFormats), .choice("\(prefix)_restart", "매기기", [("continue", "문서 끝까지 이어서"), ("section", "구역마다 새로")] + (prefix == "footnote" ? [("page", "쪽마다 새로")] : []))],
                [.text("\(prefix)_before", "앞 글자", width: 64), .text("\(prefix)_after", "뒤 글자", width: 64)],
                [.check("\(prefix)_superscript", "본문의 번호를 위 첨자로")],
            ]),
            .init("구분선", [
                [.choice("\(prefix)_line_kind", "종류", [("none", "없음")] + lineKinds), .color("\(prefix)_line_color", "색")],
                [.number("\(prefix)_line_length_mm", "길이", .millimeter, 0...500), .number("\(prefix)_line_width_mm", "굵기", .millimeter, 0.1...5, step: 0.1)],
            ]),
            .init("간격과 자리", [
                [.number("\(prefix)_above_mm", "구분선 위", .millimeter, 0...100, step: 0.5), .number("\(prefix)_below_mm", "구분선 아래", .millimeter, 0...100, step: 0.5)],
                [.number("\(prefix)_between_mm", "주석 사이", .millimeter, 0...100, step: 0.5), .choice("\(prefix)_place", "놓을 곳", places)],
            ]),
        ])
    }
}
