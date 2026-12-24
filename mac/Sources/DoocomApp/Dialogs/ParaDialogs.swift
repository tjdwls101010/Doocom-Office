import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let paraShape = DialogSpec(
        title: "문단 모양", width: 480,
        tabs: [
            .init("기본", .paraShape, [
                .init("정렬", [[.icons("align", "정렬 방식", [
                    ("justify", "양쪽 정렬", .symbol("text.justify")), ("left", "왼쪽 정렬", .symbol("text.alignleft")), ("center", "가운데 정렬", .symbol("text.aligncenter")),
                    ("right", "오른쪽 정렬", .symbol("text.alignright")), ("distribute", "배분 정렬", .symbol("arrow.left.and.right.text.vertical")),
                ])]]),
                .init("여백과 첫 줄", [
                    [.number("left_pt", "왼쪽", .point, 0...2000, step: 5), .number("right_pt", "오른쪽", .point, 0...2000, step: 5)],
                    [.number("indent_pt", "첫 줄", .point, -1000...1000, step: 5), .note("양수는 들여쓰기, 음수는 내어쓰기")],
                ]),
                .init("간격", [
                    [.choice("line_spacing_kind", "줄 간격", [("percent", "글자에 따라"), ("fixed", "고정 값"), ("gap", "여백만 지정"), ("least", "최소")]), .custom(lineSpacing)],
                    [.number("before_pt", "문단 위", .point, 0...1000), .number("after_pt", "문단 아래", .point, 0...1000)],
                ]),
                .init("줄 나눔", [
                    [.choice("break_hangul", "한글", [("word", "어절 단위"), ("letter", "글자 단위")]), .choice("break_latin", "영어", [("word", "단어"), ("hyphen", "하이픈"), ("letter", "글자")])],
                    [.number("condense", "최소 공백", .percent, 25...100, step: 5)],
                ]),
            ]),
            .init("확장", .paraShape, [
                .init("쪽 나눔", [
                    [.check("widow_orphan", "외톨이줄 보호: 한 줄만 다른 쪽에 떨어지지 않게")], [.check("keep_with_next", "다음 문단과 함께: 같은 쪽에 두기")],
                    [.check("keep_lines", "문단 보호: 문단 가운데서 쪽을 나누지 않기")], [.check("page_break_before", "문단 앞에서 항상 쪽 나누기")],
                ]),
                .init("글자 놓기", [
                    [.choice("vertical_align", "세로 정렬", [("baseline", "글꼴 기준"), ("top", "위"), ("center", "가운데"), ("bottom", "아래")])],
                    [.check("snap_to_grid", "편집 용지의 줄 격자 쓰기")], [.check("space_hangul_latin", "한글과 영어 사이를 자동으로 띄우기")], [.check("space_hangul_digit", "한글과 숫자 사이를 자동으로 띄우기")],
                ]),
            ]),
        ],
        preview: .init(height: 112, draw: ParaPreview.draw)
    )

    /// 줄 간격은 종류에 따라 단위가 달라진다.
    private static func lineSpacing(_ scope: FormScope) -> NSView {
        let percent = NumberField("줄 간격", unit: .percent, range: 0...500, step: 10, width: 92) { scope.set("line_spacing", .number($0)) }
        let points = NumberField("줄 간격", unit: .point, range: 0...1000, width: 92) { scope.set("line_spacing", .number($0)) }
        scope.model.watch {
            let isPercent = scope.string("line_spacing_kind", "percent") == "percent"
            (percent.isHidden, points.isHidden) = (!isPercent, isPercent)
            percent.show(scope.values.number("line_spacing"))
            points.show(scope.values.number("line_spacing"))
        }
        return row([percent, points])
    }

    static let tabs = DialogSpec(
        title: "탭 설정", width: 440,
        tabs: [.init("", .paraTabs, [
            .init("탭 자리", [[.custom { TabStopEditor($0) }]]),
            .init("자동 탭", [[.check("auto_left", "내어쓰기 자리에 자동 탭"), .check("auto_right", "문단 오른쪽 끝에 자동 탭")]]),
        ])]
    )

    static let paraBorder = DialogSpec(
        title: "문단 테두리·배경", width: 460,
        tabs: [.init("", .paraBorder, [
            .init("테두리", [[.custom { BorderEditor($0, inner: false) }]]),
            .init("배경", [[.color("fill", "면 색", allowsNone: true)]]),
            .init("테두리와 글 사이", [
                [.number("gap_left_mm", "왼쪽", .millimeter, 0...100), .number("gap_right_mm", "오른쪽", .millimeter, 0...100)],
                [.number("gap_top_mm", "위", .millimeter, 0...100), .number("gap_bottom_mm", "아래", .millimeter, 0...100)],
                [.check("connect", "같은 테두리의 문단끼리 이어서 두르기"), .check("ignore_margin", "문단 여백 무시")],
            ]),
        ])]
    )
}

/// 문단 모양의 미리보기. 줄을 막대로 그려 여백·들여쓰기·정렬·간격을 보인다.
@MainActor
enum ParaPreview {
    static func draw(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.paraShape)
        // 본문 폭 150mm를 칸의 폭으로 줄인다.
        let scale = rect.width / 425
        let left = rect.minX + scope.number("left_pt") * scale
        let right = rect.maxX - scope.number("right_pt") * scale
        let first = left + scope.number("indent_pt") * scale
        let spacing = scope.string("line_spacing_kind", "percent") == "percent" ? 7 * scope.number("line_spacing", 160) / 100 : 7 + scope.number("line_spacing", 10) * scale
        let step = min(max(spacing, 5.5), 18)
        var y = rect.minY + 2
        NSColor(white: 0.86, alpha: 1).setFill()
        for _ in 0..<2 { bar(rect.minX, rect.maxX, y); y += 9 }
        y += scope.number("before_pt") * scale
        NSColor(white: 0.30, alpha: 1).setFill()
        let ends: [CGFloat] = [1, 1, 1, 0.55]
        for (index, end) in ends.enumerated() {
            let start = index == 0 ? first : left
            let full = max(10, right - start)
            let width = full * (scope.string("align", "justify") == "justify" || scope.string("align") == "distribute" ? (scope.string("align") == "distribute" ? 1 : end) : [0.96, 0.88, 0.93, 0.55][index])
            switch scope.string("align", "justify") {
            case "center": bar(start + (full - width) / 2, start + (full + width) / 2, y)
            case "right": bar(right - width, right, y)
            default: bar(start, start + width, y)
            }
            y += step
        }
        y += scope.number("after_pt") * scale
        NSColor(white: 0.86, alpha: 1).setFill()
        for _ in 0..<2 { bar(rect.minX, rect.maxX, y); y += 9 }
    }

    private static func bar(_ from: CGFloat, _ to: CGFloat, _ y: CGFloat) { CGRect(x: from, y: y, width: max(2, to - from), height: 4).fill() }
}

/// 탭 자리의 목록. 줄마다 자리·종류·채울 모양을 고친다.
@MainActor
final class TabStopEditor: NSStackView {
    private static let kinds: [ChoiceField.Option] = [.init("left", "왼쪽"), .init("right", "오른쪽"), .init("center", "가운데"), .init("decimal", "소수점")]
    private static let leaders: [ChoiceField.Option] = [.init("none", "채우지 않음"), .init("dot", "점선 ······"), .init("dash", "파선 - - -"), .init("solid", "실선 ――")]
    private let scope: FormScope
    private var shown = -1

    init(_ scope: FormScope) {
        self.scope = scope
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.vertical, .leading, Space.small)
        rebuild()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private var stops: [JSONValue] { scope.values.values["tabs"]?.array ?? [] }

    private func rebuild() {
        arrangedSubviews.forEach { $0.removeFromSuperview() }
        for (index, stop) in stops.enumerated() {
            let at = NumberField("탭 자리", unit: .point, range: 0...2000, step: 5, width: 92) { [weak self] in self?.edit(index, "at_pt", .number($0)) }
            at.show(stop["at_pt"]?.number)
            let kind = ChoiceField("종류", Self.kinds) { [weak self] in self?.edit(index, "kind", .string($0)) }
            kind.show(stop["kind"]?.string)
            let leader = ChoiceField("채울 모양", Self.leaders) { [weak self] in self?.edit(index, "leader", .string($0)) }
            leader.show(stop["leader"]?.string)
            let remove = ToolButton("탭 지우기", icon: .symbol("minus.circle")) { [weak self] _ in self?.remove(index) }
            (remove.takesFocus, remove.toolTip) = (true, remove.title)
            addArrangedSubview(row([at, kind, leader, remove]))
        }
        if stops.isEmpty { addArrangedSubview(Label("정한 탭이 없습니다. 기본 간격으로 띄웁니다.", Typeface.body, Palette.secondaryText)) }
        let add = ToolButton("탭 추가", icon: .symbol("plus"), look: .named) { [weak self] _ in self?.add() }
        add.takesFocus = true
        addArrangedSubview(add)
    }

    private func edit(_ index: Int, _ key: String, _ value: JSONValue) {
        var own = stops
        guard own.indices.contains(index), case .object(var stop) = own[index] else { return }
        stop[key] = value
        own[index] = .object(stop)
        scope.set("tabs", .array(own))
    }

    private func add() {
        let last = stops.last?["at_pt"]?.number ?? 0
        scope.set("tabs", .array(stops + [["at_pt": .number(last + 40), "kind": "left", "leader": "none"]]))
        rebuild()
    }

    private func remove(_ index: Int) {
        var own = stops
        own.remove(at: index)
        scope.set("tabs", .array(own))
        rebuild()
    }
}
