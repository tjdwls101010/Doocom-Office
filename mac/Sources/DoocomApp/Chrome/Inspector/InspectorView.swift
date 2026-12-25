import AppKit
import DesignSystem
import DoocomKit

/// 오른쪽의 속성 패널. 고른 곳의 값을 보여 주고 바로 고친다.
@MainActor
final class InspectorView: Surface {
    static let width: CGFloat = 264
    private static let titles = ["글자", "문단", "쪽", "개체"]

    private let host: CommandHost
    private var controls: ControlSet
    private let scroll = NSScrollView()
    private lazy var strip = TabStrip(Self.titles, name: "속성", fills: true) { [weak self] in self?.show($0) }

    init(host: CommandHost) {
        self.host = host
        controls = ControlSet(host: host)
        super.init(Palette.chrome)
        fixed(width: Self.width)
        (scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (true, false, true)
        for view in [strip, scroll] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            strip.topAnchor.constraint(equalTo: topAnchor, constant: Space.medium), strip.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.medium),
            strip.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.medium), strip.heightAnchor.constraint(equalToConstant: Height.control),
            scroll.topAnchor.constraint(equalTo: strip.bottomAnchor, constant: Space.tiny), scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor), scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("속성 패널")
        show(0)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func update(_ state: DocumentState) {
        strip.rename(3, Shown(state) == .table ? "표" : Self.titles[3])
        controls.update(state)
    }
    func select(_ index: Int) { strip.select(index) }

    override func layout() {
        super.layout()
        FocusOrder.link(self)
    }

    /// 첫 칸에 초점을 둔다.
    func takeFocus() {
        FocusOrder.link(self)
        window?.makeFirstResponder(strip)
    }

    override func cancelOperation(_ sender: Any?) { host.returnToDocument() }

    private func show(_ index: Int) {
        // 치던 값은 받고, 앞 장의 칸들은 더 고칠 것이 없으므로 함께 버린다.
        NumberField.commitTyping(in: window)
        controls = ControlSet(host: host)
        let sections = [character, paragraph, page, object][index]()
        let list = column([], spacing: 0)
        for (position, section) in sections.enumerated() {
            if position > 0 {
                let line = Hairline()
                list.addArrangedSubview(line)
                line.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true
            }
            list.addArrangedSubview(section)
            section.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true
        }
        let holder = Flipped()
        list.pin(to: holder, insets: NSEdgeInsets(top: 0, left: Space.medium, bottom: Space.medium, right: Space.medium))
        scroll.documentView = holder
        holder.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            holder.topAnchor.constraint(equalTo: scroll.contentView.topAnchor), holder.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor),
            // 마우스를 연결하면 늘 보이는 스크롤 막대가 있을 때만 그만큼 좁아진다.
            holder.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
        ])
        FocusOrder.link(self)
    }

    // MARK: 장마다의 내용

    private func section(_ title: String, _ rows: [NSView]) -> NSView {
        let stack = column([Label(title, Typeface.strong)] + rows, spacing: Space.small)
        stack.edgeInsets = NSEdgeInsets(top: Space.medium, left: 0, bottom: Space.medium, right: 0)
        for own in rows { own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        return stack
    }

    private func line(_ name: String, _ control: NSView) -> NSView { row([Label(name, Typeface.body, Palette.secondaryText), spacer(), control]) }
    private func tools(_ ids: [CommandID]) -> NSView { row(ids.map { controls.button($0) } + [spacer()], spacing: 2) }
    private func open(_ id: CommandID) -> NSView { row([controls.button(id, .named), spacer()]) }

    private func character() -> [NSView] {
        let font = controls.field(.font, width: 160)
        // 글꼴 칸은 남는 폭을 다 쓴다.
        font.setContentHuggingPriority(.defaultLow, for: .horizontal)
        return [
            section("글꼴", [
                font,
                row([controls.field(.size, width: 76), controls.button("char.larger"), controls.button("char.smaller"), spacer()], spacing: 4),
                tools(["char.bold", "char.italic", "char.underline", "char.strike", "char.superscript", "char.subscript", "char.outline"]),
            ]),
            section("색", [line("글자 색", controls.field(.color, labeled: false)), line("음영 색", controls.field(.highlight, labeled: false))]),
            section("글자 폭과 자리", [
                line("장평", controls.field(.ratio, labeled: false, width: 96)), line("자간", controls.field(.spacing, labeled: false, width: 96)),
                line("상대 크기", controls.number("상대 크기", .percent, 10...250, 5, usual: 100, .charFormat, "relative_size")),
                line("글자 위치", controls.number("글자 위치", .percent, -100...100, 5, .charFormat, "offset")),
            ]),
            section("자세히", [open("char.shape"), open("char.plain")]),
        ]
    }

    private func paragraph() -> [NSView] {
        [
            section("정렬", [tools(["para.align.justify", "para.align.left", "para.align.center", "para.align.right", "para.align.distribute"])]),
            section("줄과 간격", [
                line("줄 간격", controls.field(.lineSpacing, labeled: false, width: 96)),
                line("문단 위", controls.number("문단 위 간격", .point, 0...1000, 1, .paraFormat, "space_before")),
                line("문단 아래", controls.number("문단 아래 간격", .point, 0...1000, 1, .paraFormat, "space_after")),
            ]),
            section("여백과 첫 줄", [
                line("왼쪽", controls.number("왼쪽 여백", .point, 0...2000, 5, .paraFormat, "margin_left")),
                line("오른쪽", controls.number("오른쪽 여백", .point, 0...2000, 5, .paraFormat, "margin_right")),
                line("첫 줄 들여쓰기", controls.number("첫 줄 들여쓰기. 음수면 내어쓰기", .point, -1000...1000, 5, .paraFormat, "indent")),
            ]),
            section("목록", [tools(["para.list.bullet", "para.list.number", "para.list.outline", "para.level.up", "para.level.down"])]),
            section("자세히", [open("para.shape"), open("para.numbering"), open("para.tabs"), open("para.border")]),
        ]
    }

    private func page() -> [NSView] {
        let size = Label("", Typeface.body)
        controls.follow { [weak size] in
            let text = { (points: Double) in Measure.text(Field.nominal(points / 72 * 25.4, among: Dialogs.paperSides), .millimeter) }
            size?.stringValue = $0.paper.map { "\(text($0.width)) × \(text($0.height))" } ?? "–"
        }
        let side = { (name: String, full: String, key: String) in self.line(name, self.controls.length(full, 0...500, .pageSetup, "set.\(key)")) }
        return [
            section("용지", [line("크기", size), open("page.setup")]),
            section("여백", [
                side("위", "위쪽 여백", "top"), side("아래", "아래쪽 여백", "bottom"), side("왼쪽", "왼쪽 여백", "left"), side("오른쪽", "오른쪽 여백", "right"), side("머리말", "머리말 여백", "header"),
                side("꼬리말", "꼬리말 여백", "footer"),
            ]),
            section("쪽 꾸미기", [open("page.header-footer"), open("page.number"), open("page.hide"), open("page.columns"), open("page.section")]),
        ]
    }

    /// 마지막 장이 무엇을 보이는가
    private enum Shown {
        case nothing, table, object
        init(_ state: DocumentState) { self = state.context.object != nil ? .object : state.context.table != nil ? .table : .nothing }
    }
    private var shown = Shown.nothing

    /// 표 안이면 표와 셀을, 그림이나 도형을 골랐으면 그것을 보인다.
    private func object() -> [NSView] {
        shown = Shown(host.state)
        if shown == .object {
            return [
                section("그림·도형", [open("object.properties"), open("object.caption")]),
                section("순서", [tools(["object.front", "object.forward", "object.backward", "object.back", "object.over-text", "object.behind-text"]), open("object.delete")]),
            ]
        }
        guard shown == .table else {
            let note = Label("표 안에 커서를 두거나 그림을 고르면 여기에 그 속성이 나타납니다.", Typeface.body, Palette.secondaryText, wraps: true)
            return [section("고른 것이 없음", [note, open("table.create"), open("insert.picture")])]
        }
        let side = { (name: String, key: String) in self.line(name, self.controls.length("셀 안 여백 \(name)", 0...500, .cellFormat, "set.padding.\(key)", fallback: .tableFormat)) }
        return [
            section("셀", [
                line("너비", controls.length("셀 너비", 1...2000, .tableResizeColumns, "width")), line("높이", controls.length("셀 높이", 1...2000, .tableResizeRows, "height")),
                line("세로 정렬", controls.cellAlignment()), tools(["cell.merge", "cell.split", "table.equalize.widths", "table.equalize.heights"]),
            ]),
            section("셀 안 여백", [side("왼쪽", "left"), side("오른쪽", "right"), side("위", "top"), side("아래", "bottom")]),
            section("줄과 칸", [tools(["table.insert.above", "table.insert.below", "table.insert.left", "table.insert.right", "table.delete.row", "table.delete.column"])]),
            section("자세히", [open("table.properties"), open("cell.border")]),
        ]
    }

    /// 고른 것의 종류가 바뀌면 마지막 장의 내용이 달라진다. 칸을 옮겨 다니는 동안에는 그대로 두어 치던 칸을 지킨다.
    func contextChanged() { if strip.selected == 3, shown != Shown(host.state) { show(3) } }
}

/// 스크롤의 내용이 위에서부터 놓이게 한다.
final class Flipped: NSView { override var isFlipped: Bool { true } }
