import DesignSystem

/// 리본에 무엇을 어디에 두는가. 기능의 이름·그림·할 일은 명령 표에 있다.
enum RibbonLayout {
    struct Tab: Sendable {
        let title: String
        let groups: [Group]
        /// 이것이 갖춰질 때만 나타나는 탭
        var need: Need?
    }

    struct Group: Sendable {
        let title: String
        /// 모두 접었을 때의 그림
        let icon: Icon
        /// 폭이 모자라면 작은 것부터 접는다.
        let importance: Int
        /// 이름 옆의 작은 단추로 여는 대화상자
        var dialog: CommandID?
        let blocks: [Block]

        var commands: [CommandID] { blocks.flatMap(\.commands) + (dialog.map { [$0] } ?? []) }
    }

    enum Block: Sendable {
        /// 그림 아래 이름이 있는 큰 단추
        case large(CommandID, short: String? = nil)
        /// 누르면 바로 하고, 아래쪽은 고를 것을 펼친다.
        case split(CommandID, [CommandID])
        /// 두 줄로 놓는 작은 것들
        case rows([Cell], [Cell])
        case styles

        var commands: [CommandID] {
            switch self {
            case .large(let id, _): [id]
            case .split(let id, let menu): [id] + menu
            case .rows(let first, let second): (first + second).compactMap(\.command)
            case .styles: ["style.dialog"]
            }
        }
    }

    enum Cell: Sendable {
        case icon(CommandID)
        /// 그림 옆에 이름이 있다. 좁아지면 이름부터 숨긴다.
        case named(CommandID)
        case field(FormatField)
        /// 좁아지면 숨기고 `…`에서 보여 준다.
        case optional(FormatField)
        case gap

        var command: CommandID? {
            switch self {
            case .icon(let id), .named(let id): id
            case .field, .optional, .gap: nil
            }
        }
    }

    static let tabs: [Tab] = [
        Tab(title: "홈", groups: [
            Group(title: "편집", icon: .symbol("doc.on.clipboard"), importance: 4, blocks: [
                .split("edit.paste", ["edit.paste", "edit.paste.special", "edit.paste.text"]), .rows([.icon("edit.cut")], [.icon("edit.copy")]), .large("edit.format.copy"),
            ]),
            Group(title: "글자", icon: .symbol("textformat"), importance: 6, dialog: "char.shape", blocks: [
                .rows([.field(.font), .field(.size), .icon("char.larger"), .icon("char.smaller")],
                      [.icon("char.bold"), .icon("char.italic"), .icon("char.underline"), .icon("char.strike"), .gap, .field(.color), .field(.highlight), .gap, .optional(.ratio), .optional(.spacing)]),
            ]),
            Group(title: "문단", icon: .symbol("text.justify"), importance: 5, dialog: "para.shape", blocks: [
                .rows([.icon("para.list.bullet"), .icon("para.list.number"), .icon("para.list.outline"), .gap, .icon("para.outdent"), .icon("para.indent")],
                      [.icon("para.align.justify"), .icon("para.align.left"), .icon("para.align.center"), .icon("para.align.right"), .gap, .field(.lineSpacing)]),
            ]),
            Group(title: "스타일", icon: .symbol("textformat.alt"), importance: 2, dialog: "style.dialog", blocks: [.styles]),
            Group(title: "넣기", icon: .symbol("plus.square"), importance: 3, blocks: [.large("table.create", short: "표"), .large("insert.picture"), .large("insert.textbox")]),
            Group(title: "찾기", icon: .symbol("magnifyingglass"), importance: 1, blocks: [.rows([.named("edit.find")], [.named("edit.replace")])]),
        ]),
        Tab(title: "입력", groups: [
            Group(title: "표", icon: .symbol("tablecells"), importance: 6, blocks: [.large("table.create")]),
            Group(title: "그림·도형", icon: .symbol("photo"), importance: 5, blocks: [
                .large("insert.picture"), .large("insert.textbox"), .rows([.named("insert.shape.rectangle"), .named("insert.shape.line")], [.named("insert.shape.ellipse")]),
            ]),
            Group(title: "문자", icon: .symbol("command.square"), importance: 2, blocks: [.large("insert.character")]),
            Group(title: "주석", icon: .footnote, importance: 4, blocks: [.large("insert.footnote"), .large("insert.endnote")]),
            Group(title: "필드와 연결", icon: .clickHere, importance: 3, blocks: [.large("insert.click-here"), .rows([.named("insert.bookmark")], [.named("insert.hyperlink")])]),
            Group(title: "나누기", icon: .symbol("arrow.down.to.line.compact"), importance: 1, blocks: [.rows([.named("page.break.page"), .named("page.break.section")], [.named("page.break.column")])]),
        ]),
        Tab(title: "서식", groups: [
            Group(title: "모양", icon: .symbol("textformat"), importance: 6, blocks: [.large("char.shape"), .large("para.shape"), .large("style.dialog")]),
            Group(title: "글자", icon: .spacing, importance: 5, blocks: [
                .rows([.field(.ratio), .icon("char.ratio.narrower"), .icon("char.ratio.wider"), .gap, .icon("char.superscript"), .icon("char.subscript")],
                      [.field(.spacing), .icon("char.spacing.narrower"), .icon("char.spacing.wider"), .gap, .icon("char.outline"), .icon("char.shadow")]),
                .large("char.plain"),
            ]),
            Group(title: "문단", icon: .symbol("text.justify"), importance: 4, blocks: [
                .rows([.icon("para.align.justify"), .icon("para.align.left"), .icon("para.align.center"), .icon("para.align.right"), .icon("para.align.distribute")],
                      [.field(.lineSpacing), .icon("para.outdent"), .icon("para.indent")]),
            ]),
            Group(title: "목록", icon: .symbol("list.bullet"), importance: 3, dialog: "para.numbering", blocks: [
                .rows([.named("para.list.bullet"), .named("para.list.number")], [.named("para.list.outline"), .icon("para.level.up"), .icon("para.level.down")]),
            ]),
            Group(title: "탭과 테두리", icon: .symbol("square.dashed"), importance: 2, blocks: [.rows([.named("para.tabs")], [.named("para.border")])]),
        ]),
        Tab(title: "쪽", groups: [
            Group(title: "용지", icon: .symbol("doc"), importance: 4, blocks: [.large("page.setup"), .large("page.columns"), .large("page.section")]),
            Group(title: "머리말과 쪽 번호", icon: .headerFooter, importance: 3, blocks: [.large("page.header-footer"), .large("page.number"), .large("page.hide")]),
            Group(title: "주석", icon: .footnote, importance: 1, blocks: [.large("page.note-shape")]),
            Group(title: "나누기", icon: .symbol("arrow.down.to.line.compact"), importance: 2, blocks: [.large("page.break.page"), .large("page.break.column"), .large("page.break.section")]),
        ]),
        Tab(title: "표", groups: [
            Group(title: "만들기", icon: .symbol("tablecells"), importance: 2, blocks: [.large("table.create"), .rows([.named("table.from-text")], [.named("table.to-text")])]),
            Group(title: "모양", icon: .symbol("slider.horizontal.3"), importance: 6, blocks: [.large("table.block"), .large("table.properties"), .large("cell.border")]),
            Group(title: "줄과 칸", icon: .rowBelow, importance: 5, blocks: [
                .rows([.named("table.insert.above"), .named("table.insert.left")], [.named("table.insert.below"), .named("table.insert.right")]),
                .rows([.named("table.delete.row")], [.named("table.delete.column")]),
            ]),
            Group(title: "셀", icon: .mergeCell, importance: 4, blocks: [.large("cell.merge"), .large("cell.split"), .rows([.named("table.equalize.widths")], [.named("table.equalize.heights")])]),
            Group(title: "지우기", icon: .symbol("trash"), importance: 1, blocks: [.large("table.delete")]),
        ]),
        Tab(title: "참고", groups: [
            Group(title: "각주와 미주", icon: .footnote, importance: 3, blocks: [.large("insert.footnote"), .large("insert.endnote"), .large("page.note-shape")]),
            Group(title: "연결", icon: .symbol("link"), importance: 2, blocks: [.large("insert.bookmark"), .large("insert.hyperlink"), .large("insert.click-here")]),
        ]),
        Tab(title: "검토", groups: [
            Group(title: "맞춤법", icon: .symbol("text.badge.checkmark"), importance: 3, blocks: [.large("tools.spelling.next"), .rows([.named("tools.spelling")], [])]),
            Group(title: "찾기", icon: .symbol("magnifyingglass"), importance: 2, blocks: [.large("edit.find"), .large("edit.replace"), .rows([.named("edit.go-to")], [])]),
            Group(title: "문서", icon: .symbol("info.circle"), importance: 1, blocks: [.large("file.information"), .large("file.password")]),
        ]),
        Tab(title: "보기", groups: [
            Group(title: "화면 구성", icon: .symbol("macwindow"), importance: 2, blocks: [.rows([.named("view.ribbon")], [.named("view.compact")])]),
            Group(title: "보이기", icon: .symbol("sidebar.left"), importance: 3, blocks: [.large("view.sidebar"), .large("view.inspector"), .large("view.ruler")]),
            Group(title: "확대", icon: .symbol("plus.magnifyingglass"), importance: 4, blocks: [
                .large("view.zoom.actual"), .large("view.zoom.width"), .large("view.zoom.page"), .rows([.named("view.zoom.in")], [.named("view.zoom.out")]),
            ]),
        ]),
        Tab(title: "그림·도형", groups: [
            Group(title: "속성", icon: .symbol("slider.horizontal.3"), importance: 3, blocks: [.large("object.properties"), .large("object.caption")]),
            Group(title: "순서", icon: .symbol("square.3.layers.3d.top.filled"), importance: 2, blocks: [.large("object.front"), .large("object.back"), .rows([.named("object.forward"), .named("object.over-text")], [.named("object.backward"), .named("object.behind-text")])]),
            Group(title: "지우기", icon: .symbol("trash"), importance: 1, blocks: [.large("object.delete")]),
        ], need: .figure),
    ]
}

/// 값을 보여 주고 바로 고치는 칸들. 리본과 속성 패널이 같은 것을 쓴다.
enum FormatField: Hashable, Sendable {
    case font, size, color, highlight, ratio, spacing, lineSpacing
}
