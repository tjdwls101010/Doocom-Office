import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let paraShape = DialogSpec(
        title: "문단 모양", width: 480,
        tabs: [
            .init("기본", .paraFormat, [
                .init("정렬", [[.icons("set.alignment", "정렬 방식", [
                    ("justify", "양쪽 정렬", .symbol("text.justify")), ("left", "왼쪽 정렬", .symbol("text.alignleft")), ("center", "가운데 정렬", .symbol("text.aligncenter")),
                    ("right", "오른쪽 정렬", .symbol("text.alignright")), ("distribute", "배분 정렬", .symbol("arrow.left.and.right.text.vertical")), ("distribute_words", "나눔 정렬", .symbol("arrow.left.and.right")),
                ])]]),
                .init("여백과 첫 줄", [
                    [.length("set.margin_left", "왼쪽", .point, 0...2000, step: 5), .length("set.margin_right", "오른쪽", .point, 0...2000, step: 5)],
                    [.custom(firstLine)],
                ]),
                .init("간격", [
                    [.custom(lineSpacing)],
                    [.length("set.space_before", "문단 위", .point, 0...1000), .length("set.space_after", "문단 아래", .point, 0...1000)],
                ]),
                .init("줄 나눔", [
                    [.choice("set.hangul_break", "한글", [("word", "어절"), ("character", "글자")]), .choice("set.latin_break", "영어", [("word", "단어"), ("hyphen", "하이픈"), ("character", "글자")])],
                    [.custom(leastSpace)],
                ]),
            ]),
            .init("확장", .paraFormat, [
                .init("쪽 나눔", [
                    [.check("set.widow_orphan", "외톨이줄 보호: 한 줄만 다른 쪽에 떨어지지 않게")], [.check("set.keep_with_next", "다음 문단과 함께: 같은 쪽에 두기")],
                    [.check("set.keep_lines", "문단 보호: 문단 가운데서 쪽을 나누지 않기")], [.check("set.page_break_before", "문단 앞에서 항상 쪽 나누기")],
                ]),
                .init("글자 놓기", [
                    [.choice("set.vertical_alignment", "세로 정렬", [("baseline", "글꼴 기준"), ("top", "위"), ("center", "가운데"), ("bottom", "아래")]), .choice("set.wrap", "줄이 넘치면", [("break", "줄을 바꿈"), ("squeeze", "한 줄에 좁혀 넣음"), ("overflow", "넘친 채로 둠")])],
                    [.check("set.snap_to_grid", "편집 용지의 줄 격자 쓰기")], [.check("set.font_line_height", "글꼴에 어울리는 줄 높이")],
                    [.check("set.space_hangul_latin", "한글과 영어 사이를 자동으로 띄우기")], [.check("set.space_hangul_digit", "한글과 숫자 사이를 자동으로 띄우기")],
                ]),
            ]),
        ],
        preview: .init(height: 112, draw: ParaPreview.draw), isLive: true
    )

    /// 엔진은 들여쓰기를 양수로, 내어쓰기를 음수로 센다. 화면에서는 종류를 고르고 수는 늘 양수다.
    private static func firstLine(_ scope: FormScope) -> NSView {
        let indent = { scope["set.indent"]?.length(in: .point) }
        let size = scope.numberField("첫 줄", unit: .point, range: -1000...1000, step: 5) { new in
            // 보통인 채로 수를 넣으면 들여쓰려는 것이고, 음수를 치면 내어쓰려는 것이다.
            scope.set("set.indent", .points(new > 0 && indent() ?? 0 < 0 ? -new : new))
        }
        let kind = ChoiceField("첫 줄의 종류", [.init("none", "보통"), .init("in", "들여쓰기"), .init("out", "내어쓰기")]) { new in
            let now = abs(indent() ?? 0)
            let some = now == 0 ? 10 : now
            scope.set("set.indent", .points(new == "none" ? 0 : new == "in" ? some : -some))
        }
        scope.model.watch {
            kind.show(indent().map { $0 == 0 ? "none" : $0 > 0 ? "in" : "out" })
            size.show(indent().map(abs))
        }
        return row([Label("첫 줄", Typeface.body, Palette.secondaryText), kind, size])
    }

    /// 줄 간격은 종류마다 이름과 단위가 다르다: `{"percent": 160}`, `{"fixed": "20pt"}`
    private static func lineSpacing(_ scope: FormScope) -> NSView {
        let kinds = [("percent", "글자에 따라"), ("fixed", "고정 값"), ("between", "여백만 지정"), ("at_least", "최소")]
        let kind = { scope["set.line_spacing"]?.object?.keys.first }
        let choice = ChoiceField("줄 간격 종류", kinds.map { .init($0.0, $0.1) }) { new in
            // 종류를 바꾸면 그 종류에서 흔한 값으로 시작한다.
            scope.set("set.line_spacing", [new: new == "percent" ? 160 : new == "between" ? "5pt" : .points(scope.model.state.em * 1.6)])
        }
        let percent = scope.numberField("줄 간격", unit: .percent, range: 0...500, step: 10, usual: 160) { scope.set("set.line_spacing", ["percent": .number($0)]) }
        let points = scope.numberField("줄 간격", unit: .point, range: 0...1000) { value in kind().map { scope.set("set.line_spacing", [$0: .points(value)]) } }
        scope.model.watch {
            choice.show(kind())
            (percent.isHidden, points.isHidden) = (kind() != "percent" && kind() != nil, kind() == "percent" || kind() == nil)
            percent.show(scope["set.line_spacing.percent"]?.number)
            points.show(kind().flatMap { scope["set.line_spacing.\($0)"]?.length(in: .point) })
        }
        return row([Label("줄 간격", Typeface.body, Palette.secondaryText), choice, percent, points])
    }

    /// 화면은 한글처럼 "빈칸을 얼마까지 남기는가"로, 엔진은 "얼마를 줄이는가"로 센다.
    private static func leastSpace(_ scope: FormScope) -> NSView {
        let own = scope.numberField("최소 공백", unit: .percent, range: 25...100, step: 5, usual: 100) { scope.set("set.condense", .number(100 - $0)) }
        scope.model.watch { own.show(scope["set.condense"]?.number.map { 100 - $0 }) }
        return row([Label("최소 공백", Typeface.body, Palette.secondaryText), own])
    }

    static let tabs = DialogSpec(
        title: "탭 설정", width: 440,
        tabs: [.init("", .paraFormat, [
            .init("탭 자리", [[.custom { TabStopEditor($0) }]]),
            .init("자동 탭", [[.check("set.tabs.auto_left", "내어쓰기 자리에 자동 탭"), .check("set.tabs.auto_right", "문단 오른쪽 끝에 자동 탭")]]),
        ])]
    )

    static let paraBorder = DialogSpec(
        title: "문단 테두리·배경", width: 460,
        tabs: [.init("", .paraFormat, [
            .init("테두리", [[.custom { scope in
                BorderEditor(scope, [.left, .right, .top, .bottom], fill: "set.border.fill", line: { scope["set.border.\($0.rawValue)"] }, draw: { scope.set("set.border.\($0.rawValue)", $1) },
                             isDrawn: { scope.properties.details?["drawn"]?.array?.contains(.string($0.rawValue)) == true })
            }]]),
            .init("배경", [[.color("set.border.fill", "면 색", allowsNone: true)]]),
            .init("테두리와 글 사이", sides("set.border_padding") + [[.check("set.border_connect", "같은 테두리의 문단끼리 이어서 두르기"), .check("set.border_ignore_margin", "문단 여백 무시")]]),
        ])]
    )
}

/// 문단 모양의 미리보기. 줄을 막대로 그려 여백·들여쓰기·정렬·간격을 보인다.
@MainActor
enum ParaPreview {
    static func draw(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.engine(.paraFormat))
        // 본문 폭 150mm를 칸의 폭으로 줄인다.
        let scale = rect.width / 425
        let left = rect.minX + scope.points("set.margin_left") * scale
        let right = rect.maxX - scope.points("set.margin_right") * scale
        let first = left + scope.points("set.indent") * scale
        let own = scope["set.line_spacing"]?.object?.first
        let length = own?.value.length(in: .point) ?? 10
        let spacing = own?.key == "fixed" || own?.key == "at_least" ? length * scale * 0.7 : own?.key == "between" ? 7 + length * scale : 7 * scope.number("set.line_spacing.percent", 160) / 100
        let step = min(max(spacing, 5.5), 18)
        var y = rect.minY + 2
        NSColor(white: 0.86, alpha: 1).setFill()
        for _ in 0..<2 { bar(rect.minX, rect.maxX, y); y += 9 }
        y += scope.points("set.space_before") * scale
        NSColor(white: 0.30, alpha: 1).setFill()
        let align = scope.string("set.alignment", "justify")
        let ends: [CGFloat] = [1, 1, 1, 0.55]
        for (index, end) in ends.enumerated() {
            let start = index == 0 ? first : left
            let full = max(10, right - start)
            let width = full * (align == "justify" || align.hasPrefix("distribute") ? (align == "justify" ? end : 1) : [0.96, 0.88, 0.93, 0.55][index])
            switch align {
            case "center": bar(start + (full - width) / 2, start + (full + width) / 2, y)
            case "right": bar(right - width, right, y)
            default: bar(start, start + width, y)
            }
            y += step
        }
        y += scope.points("set.space_after") * scale
        NSColor(white: 0.86, alpha: 1).setFill()
        for _ in 0..<2 { bar(rect.minX, rect.maxX, y); y += 9 }
    }

    private static func bar(_ from: CGFloat, _ to: CGFloat, _ y: CGFloat) { CGRect(x: from, y: y, width: max(2, to - from), height: 4).fill() }
}

/// 탭 자리의 목록. 줄마다 자리·종류·채울 모양을 고친다.
@MainActor
final class TabStopEditor: NSStackView {
    private static let kinds: [ChoiceField.Option] = [.init("left", "왼쪽"), .init("right", "오른쪽"), .init("center", "가운데"), .init("decimal", "소수점")]
    private static let leaders: [ChoiceField.Option] = [.init("none", "채우지 않음"), .init("dot", "점선 ······"), .init("dash", "파선 - - -"), .init("solid", "실선 ――"), .init("dash_dot", "일점쇄선 -·-"), .init("circle", "원형 점선 ●●●")]
    private let scope: FormScope
    private var rows = -1

    init(_ scope: FormScope) {
        self.scope = scope
        super.init(frame: .zero)
        (orientation, alignment, spacing) = (.vertical, .leading, Space.small)
        // 탭의 수가 달라졌을 때만 줄을 다시 만든다. 대화상자가 Tab의 차례를 잇기 전에 끝나야 한다.
        scope.model.watch { [weak self] in self.map { if $0.rows != $0.stops.count { $0.rebuild() } } }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private var stops: [JSONValue] { scope["set.tabs.stops"]?.array ?? [] }

    private func rebuild() {
        rows = stops.count
        arrangedSubviews.forEach { $0.removeFromSuperview() }
        for (index, stop) in stops.enumerated() {
            let at = scope.numberField("탭 자리", unit: .point, range: 0...2000, step: 5) { [weak self] in self?.edit(index, "position", .points($0)) }
            at.show(stop["position"]?.length(in: .point))
            let kind = ChoiceField("종류", Self.kinds) { [weak self] in self?.edit(index, "alignment", .string($0)) }
            kind.show(stop["alignment"]?.string)
            let leader = ChoiceField("채울 모양", Self.leaders) { [weak self] in self?.edit(index, "leader", .string($0)) }
            leader.show(stop["leader"]?.string)
            let remove = ToolButton("탭 지우기", icon: .symbol("minus.circle")) { [weak self] _ in self?.remove(index) }
            (remove.takesFocus, remove.toolTip) = (true, remove.title)
            addArrangedSubview(row([at, kind, leader, remove]))
        }
        if stops.isEmpty { addArrangedSubview(Label(scope.properties.isMixed("set.tabs.stops") ? "고른 문단들의 탭이 서로 다릅니다. 탭을 추가하면 모두 바뀝니다." : "정한 탭이 없습니다. 기본 간격으로 띄웁니다.", Typeface.body, Palette.secondaryText)) }
        let add = ToolButton("탭 추가", icon: .symbol("plus"), look: .named) { [weak self] _ in self?.add() }
        add.takesFocus = true
        addArrangedSubview(add)
    }

    private func edit(_ index: Int, _ key: String, _ value: JSONValue) {
        var own = stops
        guard own.indices.contains(index) else { return }
        own[index].set(key, value)
        scope.set("set.tabs.stops", .array(own))
    }

    private func add() {
        let last = stops.last?["position"]?.length(in: .point) ?? 0
        scope.set("set.tabs.stops", .array(stops + [["position": .points(last + 40), "alignment": "left", "leader": "none"]]))
    }

    private func remove(_ index: Int) {
        var own = stops
        own.remove(at: index)
        scope.set("set.tabs.stops", .array(own))
    }
}
