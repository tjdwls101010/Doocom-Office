import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 대화상자 하나를 진짜 문서에서 열어 한 가지를 바꾸는 일. `before`는 열었을 때 그 칸에 보여야 하는 것이고, `after`는 확인한 뒤 엔진이 답해야 하는 값이다.
struct DialogCase: Sendable, CustomTestStringConvertible {
    enum Place: Sendable { case text, cells, picture, box }
    let id: DialogID
    var place = Place.text
    var tab = 0
    let field: String
    var number = 0
    let before: String
    let input: String
    /// `명령|길`: 문서에서 바뀌어야 하는 단 하나
    let path: String
    let after: JSONValue
    /// 엔진이 함께 바꾸는 것이 당연한 것들
    var along: [String] = []

    var testDescription: String { "\(id.rawValue) \(field)" }
}

@MainActor
struct DialogTests {
    private func pick(_ place: DialogCase.Place) -> Bench.Pick {
        switch place {
        case .text: .text(Report.body, 0, 5)
        case .cells: .cells("r2c1:r3c2")
        case .picture: .object(Report.picture)
        case .box: .object(Report.box)
        }
    }

    private func open(_ id: DialogID, in bench: Bench, tab: Int = 0) throws -> (DialogController, Hand) {
        bench.window.present(id)
        let dialog = try #require(bench.window.dialog)
        dialog.view.select(tab)
        return (dialog, Hand(view: dialog.view))
    }

    nonisolated static let cases: [DialogCase] = [
        .init(id: .charShape, field: "크기", before: "10 pt", input: "12.5", path: "char.format|size", after: "12.5pt"),
        .init(id: .charShape, field: "글꼴", before: "함초롬바탕", input: "맑은 고딕", path: "char.format|font", after: "맑은 고딕"),
        .init(id: .charShape, field: "장평", before: "100%", input: "90", path: "char.format|ratio", after: 90),
        .init(id: .charShape, field: "진하게", before: "끔", input: "", path: "char.format|bold", after: true),
        .init(id: .charShape, field: "첨자", before: "없음", input: "위 첨자", path: "char.format|script", after: "superscript"),
        .init(id: .charShape, field: "글자 색", before: "#000000", input: "#ff0000", path: "char.format|color", after: "#FF0000"),
        .init(id: .charShape, field: "음영 색", before: "none", input: "#ffff00", path: "char.format|shade", after: "#FFFF00"),
        .init(id: .charShape, tab: 1, field: "외곽선", before: "없음", input: "점선", path: "char.format|outline", after: "dot"),
        .init(id: .charShape, tab: 1, field: "양각·음각", before: "없음", input: "양각", path: "char.format|relief", after: "raised"),
        .init(id: .charShape, tab: 1, field: "강조점", before: "없음", input: "흰 동그라미", path: "char.format|emphasis", after: 2),
        .init(id: .charShape, tab: 1, field: "커닝", before: "끔", input: "", path: "char.format|kerning", after: true),
        .init(id: .paraShape, field: "가운데 정렬", before: "끔", input: "", path: "para.format|alignment", after: "center"),
        .init(id: .paraShape, field: "왼쪽", before: "0 pt", input: "20", path: "para.format|margin_left", after: "20pt"),
        .init(id: .paraShape, field: "첫 줄", before: "0 pt", input: "-1글자", path: "para.format|indent", after: "-10pt"),
        .init(id: .paraShape, field: "줄 간격", before: "160%", input: "180", path: "para.format|line_spacing.percent", after: 180),
        .init(id: .paraShape, field: "한글", before: "글자", input: "어절", path: "para.format|hangul_break", after: "word"),
        .init(id: .paraShape, field: "최소 공백", before: "100%", input: "75", path: "para.format|condense", after: 25),
        .init(id: .paraShape, tab: 1, field: "문단 앞에서 항상 쪽 나누기", before: "끔", input: "", path: "para.format|page_break_before", after: true),
        .init(id: .paraShape, tab: 1, field: "줄이 넘치면", before: "줄을 바꿈", input: "한 줄에 좁혀 넣음", path: "para.format|wrap", after: "squeeze"),
        .init(id: .tabs, field: "내어쓰기 위치에 자동 탭", before: "끔", input: "", path: "para.format|tabs.auto_left", after: true),
        .init(id: .paraBorder, field: "선을 그을 변/아래", before: "끔", input: "", path: "para.format|border.bottom.kind", after: "solid", along: ["para.format.border.bottom"]),
        .init(id: .paraBorder, field: "면 색", before: "none", input: "#eeeeee", path: "para.format|border.fill", after: "#EEEEEE"),
        .init(id: .paraBorder, field: "왼쪽", before: "0 mm", input: "2", path: "para.format|border_padding.left", after: "5.67pt"),
        .init(id: .table, place: .cells, field: "나누기", before: "셀 안에서도 나누기", input: "나누지 않기", path: "table.format|page_break", after: "none"),
        .init(id: .table, place: .cells, field: "셀 사이/간격", before: "0 mm", input: "1", path: "table.format|spacing", after: "2.83pt", along: ["table.resize"]),
        .init(id: .table, place: .cells, field: "너비", before: "148 mm", input: "120", path: "table.resize|width", after: "340.16pt", along: ["table.resize_columns", "table.resize"]),
        .init(id: .table, place: .cells, tab: 1, field: "가운데", before: "켬", input: "", path: "cell.format|vertical_alignment", after: "center"),
        .init(id: .table, place: .cells, tab: 1, field: "세로 정렬/아래", before: "끔", input: "", path: "cell.format|vertical_alignment", after: "bottom"),
        .init(id: .table, place: .cells, tab: 1, field: "셀 보호: 글을 고치지 못하게", before: "끔", input: "", path: "cell.format|protected", after: true),
        .init(id: .table, place: .cells, tab: 1, field: "너비", before: "37 mm", input: "30", path: "table.resize_columns|width", after: "85.04pt", along: ["table.resize"]),
        .init(id: .table, place: .cells, tab: 2, field: "글자처럼 취급", before: "끔", input: "", path: "object.format|as_character", after: true),
        .init(id: .cellBorder, place: .cells, field: "대각선 ＼", before: "끔", input: "", path: "cell.border|lines.diagonal_down.kind", after: "solid", along: ["cell.border.lines.diagonal_down", "cell.border.drawn"]),
        .init(id: .cellBorder, place: .cells, field: "면 색", before: "none", input: "#ddeeff", path: "cell.format|fill", after: "#DDEEFF"),
        .init(id: .cellBorder, place: .cells, field: "무늬", before: "없음", input: "십자", path: "cell.format|hatch.kind", after: "cross", along: ["cell.format.hatch"]),
        .init(id: .object, place: .picture, field: "너비", before: "50 mm", input: "60", path: "object.resize|width", after: "170.08pt", along: ["object.resize", "object.caption"]),
        .init(id: .object, place: .picture, field: "좌우 대칭", before: "끔", input: "", path: "object.turn|flip_horizontal", after: true),
        .init(id: .object, place: .picture, tab: 2, field: "밝기", before: "0%", input: "20", path: "picture.format|brightness", after: 20),
        .init(id: .object, place: .picture, tab: 2, field: "색", before: "그대로", input: "회색조", path: "picture.format|effect", after: "grayscale"),
        .init(id: .object, place: .picture, tab: 3, field: "개체와의 간격", before: "3 mm", input: "5", path: "object.caption|caption.gap", after: "14.17pt"),
        .init(id: .object, place: .box, tab: 1, field: "글 뒤로", before: "끔", input: "", path: "object.format|wrap", after: "behind_text"),
        .init(id: .object, place: .box, tab: 1, field: "정렬", before: "왼쪽", input: "오른쪽", path: "object.format|horizontal.align", after: "end"),
        .init(id: .object, place: .box, tab: 2, field: "면 색", before: "#FFFFFF", input: "none", path: "shape.format|fill", after: "none"),
        .init(id: .object, place: .box, tab: 2, field: "종류", before: "실선", input: "파선", path: "shape.format|line.kind", after: "dash"),
        .init(id: .pageSetup, field: "위쪽", before: "20 mm", input: "25", path: "page.setup|top", after: "70.87pt"),
        .init(id: .pageSetup, field: "용지 종류", before: "A4 (210 × 297 mm)", input: "B5 (182 × 257 mm)", path: "page.setup|width", after: "515.91pt", along: ["page.setup.height", "table"]),
        .init(id: .pageSetup, field: "가로", before: "끔", input: "", path: "page.setup|landscape", after: true, along: ["page.setup.width", "page.setup.height"]),
        .init(id: .pageSetup, field: "제본", before: "한쪽", input: "맞쪽", path: "page.setup|binding", after: "facing"),
        .init(id: .section, field: "그림", before: "앞에서 이어서", input: "새 번호로 시작", path: "section.format|figure_start", after: 1),
        .init(id: .section, field: "구역의 첫 쪽", before: "어느 쪽이나", input: "홀수 쪽에서", path: "section.format|starts_on", after: "odd"),
        .init(id: .section, field: "머리말", before: "끔", input: "", path: "section.format|hide_header", after: true),
        .init(id: .section, field: "기본 탭 간격", before: "40 pt", input: "30", path: "section.format|default_tab", after: "30pt"),
        .init(id: .columns, field: "개수", before: "1", input: "2", path: "column.format|count", after: 2, along: ["column.format.gap"]),
        .init(id: .pageNumber, field: "쪽 번호 위치", before: "없음", input: "가운데 아래", path: "page.number|place.align", after: "center", along: ["page.number.place", "page.number.dash", "글"]),
        .init(id: .noteShape, field: "모양", before: "1, 2, 3", input: "①, ②, ③", path: "note.footnote|number", after: "circled_digit"),
        .init(id: .noteShape, field: "구분선 위", before: "3 mm", input: "4", path: "note.footnote|above_line", after: "11.34pt"),
        .init(id: .noteShape, tab: 1, field: "위치", before: "문서의 끝", input: "구역의 끝", path: "note.endnote|place", after: "section_end"),
        .init(id: .information, tab: 1, field: "제목", before: "", input: "사업 계획", path: "document.information|title", after: "사업 계획"),
        .init(id: .styles, field: "스타일", before: "바탕글", input: "본문", path: "스타일|", after: "본문", along: ["para.format.margin_left"]),
        .init(id: .numbering, field: "글머리표", before: "", input: "검은 네모", path: "목록|", after: "bullet", along: ["list.bullet", "para.format"]),
    ]

    @Test("지금 값을 보이고, 하나를 바꾸면 문서의 그것만 바뀌고, 한 번에 되돌려진다", arguments: cases)
    func changesOneThing(own: DialogCase) throws {
        let bench = try Bench.report(pick(own.place))
        let before = try bench.snapshot()
        let (dialog, hand) = try open(own.id, in: bench, tab: own.tab)
        #expect(hand.shown(own.field, own.number) == own.before, "열었을 때 보이는 값")
        try hand.set(own.field, own.input, own.number)
        dialog.confirm()
        #expect(bench.window.dialog == nil, "대화상자가 닫히지 않았다")
        let after = try bench.snapshot()
        let parts = own.path.split(separator: "|", omittingEmptySubsequences: false).map(String.init)
        let name = parts[1].isEmpty ? parts[0] : "\(parts[0]).\(parts[1])"
        // 언어마다 있는 값은 일곱 언어가 함께 바뀐다.
        let now = after[name] ?? after[name + ".hangul"]
        #expect(now == own.after)
        let allowed = [name] + own.along
        let others = Bench.changes(before, after).filter { change in !allowed.contains { change == $0 || change.hasPrefix($0) } }
        #expect(others.isEmpty, "한 번에 함께 바뀐 것: \(others.map { "\($0): \(before[$0] ?? "없음") → \(after[$0] ?? "없음")" })")
        if own.before != "켬" || own.field != "가운데" { #expect(!Bench.changes(before, after).isEmpty) }
        guard before != after else { return }
        #expect(bench.session.undo())
        try bench.pick(pick(own.place))
        let left = Bench.changes(before, try bench.snapshot())
        #expect(left.isEmpty, "되돌리기 한 번으로 돌아오지 않았다: \(left)")
    }

    @Test("손대지 않고 확인하면 문서도 되돌리기 기록도 그대로다", arguments: [DialogID.charShape, .paraShape, .tabs, .paraBorder, .pageSetup, .section, .columns, .pageNumber, .noteShape, .information, .table, .cellBorder, .object])
    func untouched(id: DialogID) throws {
        let place: DialogCase.Place = [.table, .cellBorder].contains(id) ? .cells : id == .object ? .picture : .text
        let bench = try Bench.report(pick(place))
        let before = try bench.snapshot()
        let (dialog, _) = try open(id, in: bench)
        dialog.confirm()
        #expect(bench.window.dialog == nil)
        let after = try bench.snapshot()
        let changed = Bench.changes(before, after)
        #expect(changed.isEmpty, "\(changed.map { "\($0): \(before[$0] ?? "없음") → \(after[$0] ?? "없음")" })")
    }

    // MARK: 섞인 값

    @Test("섞인 곳에서는 섞였다고 보이고, 바꾼 것만 모두 같아지고 나머지는 저마다 그대로다")
    func mixedCharacters() throws {
        // 제목은 20pt 진하게, 본문은 10pt 보통이다.
        let bench = try Bench.report(.span("s1/p1@0", "s1/p3@5"))
        let (dialog, hand) = try open(.charShape, in: bench)
        #expect(hand.shown("크기") == "" && hand.shown("진하게") == "혼합" && hand.shown("자간") == "0%")
        try hand.set("자간", "-5")
        dialog.confirm()
        for (at, size, bold) in [("s1/p1", "20pt", true), ("s1/p2", "14pt", true), ("s1/p3", "10pt", false)] {
            try bench.pick(.text(at, 0, 2))
            #expect(bench.value("char.format", "set.spacing.hangul") == -5)
            #expect(bench.value("char.format", "set.size") == .string(size) && bench.value("char.format", "set.bold") == .bool(bold), "\(at)의 다른 값이 바뀌었다")
        }
        // 섞인 것을 고르면 모두 그 값이 된다.
        try bench.pick(.span("s1/p1@0", "s1/p3@5"))
        let (again, other) = try open(.charShape, in: bench)
        try other.set("진하게")
        again.confirm()
        #expect(bench.value("char.format", "set.bold") == true)
        #expect(bench.session.undo() && bench.session.undo())
        try bench.pick(.text("s1/p3", 0, 2))
        #expect(bench.value("char.format", "set.spacing.hangul") == 0 && bench.value("char.format", "set.bold") == false)
    }

    @Test("섞인 문단과 섞인 칸에서도 그렇다")
    func mixedParagraphsAndCells() throws {
        let bench = try Bench.report(.span("s1/p1@0", "s1/p3@5"))
        let (dialog, hand) = try open(.paraShape, in: bench)
        #expect(hand.shown("가운데 정렬") == "끔" && hand.shown("양쪽 정렬") == "끔", "정렬이 섞였으면 아무것도 켜지 않는다")
        #expect(hand.shown("문단 아래") == "")
        try hand.set("오른쪽", "5")
        dialog.confirm()
        try bench.pick(.text("s1/p1", 0, 2))
        #expect(bench.value("para.format", "set.alignment") == "center" && bench.value("para.format", "set.space_after") == "10pt" && bench.value("para.format", "set.margin_right") == "5pt")

        // 첫 줄은 면 색과 제목 셀이 있고 둘째 줄은 없다.
        try bench.pick(.cells("r1c1:r2c1"))
        let (cells, fields) = try open(.table, in: bench, tab: 1)
        #expect(fields.shown("제목 셀") == "혼합")
        try fields.set("세로 정렬/위")
        cells.confirm()
        try bench.pick(.cells("r1c1"))
        #expect(bench.value("cell.format", "set.vertical_alignment") == "top" && bench.value("cell.format", "set.header") == true && bench.value("cell.format", "set.fill") == "#E8EEF9")
        try bench.pick(.cells("r2c1"))
        #expect(bench.value("cell.format", "set.vertical_alignment") == "top" && bench.value("cell.format", "set.header") == false)
    }

    @Test("한 언어의 글꼴만 바꾸면 나머지 언어는 그대로다")
    func perLanguage() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.charShape, in: bench)
        try hand.set("언어", "영문")
        try hand.set("글꼴", "Arial")
        try hand.set("언어", "대표(모든 언어)")
        #expect(dialog.view.form.descendants(FontField.self).first?.text == "함초롬바탕 외", "언어마다 다르면 한글의 것과 '외'로 말한다")
        dialog.confirm()
        #expect(bench.value("char.format", "set.font.latin") == "Arial" && bench.value("char.format", "set.font.hangul") == "함초롬바탕")
    }

    @Test("고른 글이 없으면 이어서 치는 글의 모양이 바뀐다")
    func typingFormat() throws {
        let bench = try Bench.report(.caret("s1/p3@3"))
        let (dialog, hand) = try open(.charShape, in: bench)
        try hand.set("진하게")
        dialog.confirm()
        bench.window.perform("char.larger")
        bench.page.insertText("새", replacementRange: NSRange(location: NSNotFound, length: 0))
        try bench.pick(.text("s1/p3", 3, 4))
        #expect(bench.value("char.format", "set.bold") == true && bench.value("char.format", "set.size") == "11pt")
        try bench.pick(.text("s1/p3", 0, 3))
        #expect(bench.value("char.format", "set.bold") == false && bench.value("char.format", "set.size") == "10pt")
    }

    // MARK: 말한 대로 하는가

    @Test("캡션의 글을 쳤다가 지우면 있던 캡션이 남고, 없애는 것도 된다")
    func captionKept() throws {
        let bench = try Bench.report(.object(Report.picture))
        let caption = { bench.session.paragraphs.first { $0.at.hasPrefix(Report.picture + "/caption") }?.text }
        let before = try #require(caption())
        for removes in [false, true] {
            let (dialog, hand) = try open(.object, in: bench, tab: 3)
            try hand.set("글", "새 글")
            try hand.set("글", "")
            if removes { try hand.set("캡션 위치", "없음") } else { try hand.set("개체와의 간격", "7") }
            dialog.confirm()
            #expect(bench.window.dialog == nil, "\(dialog.view.model.problem ?? "")")
            #expect(caption() == (removes ? nil : before))
        }
    }

    @Test("고른 곳에서만을 켜면 하나씩 바꾸기가 고른 곳의 밖을 바꾸지 않고 까닭을 말한다")
    func onlyInSelection() throws {
        let bench = try Bench.report(.text("s1/p3", 0, 5))
        let texts = bench.session.paragraphs.map(\.text)
        let (dialog, hand) = try open(.replace, in: bench)
        try hand.set("찾을 말", "계획")
        try hand.set("바꿀 말", "일정")
        try hand.set("선택 부분에서만")
        let place = bench.session.place
        for button in [try #require(dialog.view.stops.compactMap { $0 as? PushButton }.first { $0.title == "바꾸고 다음" }), dialog.view.confirm!] {
            button.press()
            #expect(dialog.view.model.problem?.contains("모두 바꾸기에 적용됩니다") == true && bench.session.place == place)
        }
        #expect(bench.session.paragraphs.map(\.text) == texts)
        dialog.close()
        // 떠 있는 동안 고른 것이 바뀔 수 있으므로, 고른 글이 없으면 누를 때 말한다.
        try bench.pick(.caret("s1/p3@0"))
        let (again, other) = try open(.replace, in: bench)
        try other.set("찾을 말", "계획")
        try other.set("선택 부분에서만")
        try #require(again.view.stops.compactMap { $0 as? PushButton }.first { $0.title == "모두 지우기" }).press()
        #expect(again.view.model.problem?.contains("먼저 본문에서 바꿀 부분을") == true && bench.session.paragraphs.map(\.text) == texts)
        again.close()
    }

    @Test("주석 번호의 앞뒤 글자가 없으면 칸이 비고, 비우면 없어진다")
    func noteMarks() throws {
        let bench = try Bench.report(.caret("s1/p5@0"))
        let now = { bench.value("note.format", "set.prefix") }
        let (add, first) = try open(.noteShape, in: bench)
        #expect(first.shown("앞 글자") != "none" && first.shown("뒤 글자") != "none")
        try first.set("앞 글자", "(")
        add.confirm()
        #expect(now() == "(")
        let (clear, second) = try open(.noteShape, in: bench)
        #expect(second.shown("앞 글자") == "(")
        try second.set("앞 글자", "")
        clear.confirm()
        #expect(now() == "none")
    }

    @Test("글 칸에는 none이라는 말도 칠 수 있다")
    func typingNone() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.replace, in: bench)
        try hand.set("찾을 말", "none")
        #expect(hand.shown("찾을 말") == "none")
        dialog.close()
    }

    @Test("링크의 갈래를 책갈피로 바꾸면 앞에 쓰던 주소를 책갈피로 보내지 않는다")
    func linkKind() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.hyperlink, in: bench)
        try hand.set("주소", "www.example.com")
        try hand.set("연결할 곳", "이 문서의 책갈피")
        dialog.confirm()
        #expect(dialog.view.model.problem?.contains("연결할 책갈피가 없습니다") == true)
        dialog.close()
    }

    @Test("꺼진 칸에는 첫 초점을 두지 않는다")
    func firstFocus() throws {
        let bench = try Bench.report()
        let (dialog, _) = try open(.goTo, in: bench)
        #expect((dialog.view.firstStop as? NSTextField)?.accessibilityLabel() == "쪽")
        dialog.close()
    }

    @Test("칸 하나에서는 합친 뒤 나누기를 켤 수 없고, 구분선이 없으면 길이도 없다")
    func offWhenMeaningless() throws {
        let bench = try Bench.report(.caret("\(Report.table)/r2c2/p1"))
        let box = { (dialog: DialogController, name: String) in dialog.view.form.descendants(CheckBox.self).first { $0.title == name } }
        let (split, _) = try open(.splitCell, in: bench)
        #expect(try #require(box(split, "선택한 셀을 합친 후 나누기")).isEnabled == false)
        split.close()
        try bench.pick(.cells("r2c1:r2c2"))
        let (again, _) = try open(.splitCell, in: bench)
        #expect(try #require(box(again, "선택한 셀을 합친 후 나누기")).isEnabled)
        again.close()
        let (notes, hand) = try open(.noteShape, in: bench)
        let length = try #require(notes.view.form.descendants(ChoiceField.self).first { $0.accessibilityLabel() == "구분선 길이" })
        #expect(length.isEnabled)
        try hand.set("종류", "없음")
        #expect(!length.isEnabled)
        notes.close()
    }

    // MARK: 여러 가지를 함께 하는 것들

    @Test("탭을 더하고 고친다")
    func tabStops() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.tabs, in: bench)
        try hand.set("탭 추가")
        try hand.set("탭 위치", "100")
        try hand.set("종류", "오른쪽")
        try hand.set("채울 모양", "점선 ······")
        dialog.confirm()
        #expect(bench.value("para.format", "set.tabs.stops") == [["position": "100pt", "alignment": "right", "leader": "dot"]])
        #expect(bench.session.undo() && bench.value("para.format", "set.tabs.stops") == [])
    }

    @Test("켜진 변에 바로 적용을 끄면 누른 변에만 긋고, 여러 변에 그은 것은 되돌리기 한 번이다")
    func cellBorders() throws {
        let bench = try Bench.report(.cells("r2c1:r3c2"))
        let (dialog, hand) = try open(.cellBorder, in: bench)
        #expect(hand.shown("왼쪽") == "켬" && hand.shown("안쪽 세로") == "켬")
        try hand.set("선택한 변에 바로 적용")
        try hand.set("굵기", "0.5 mm")
        try hand.set("선 종류", "두 줄")
        try hand.set("왼쪽")
        try hand.set("오른쪽")
        try hand.set("면 색", "#ffeecc")
        dialog.confirm()
        let lines = try bench.session.properties(of: "cell.border").details
        #expect(lines?[path: "lines.left.width"] == "0.5mm" && lines?[path: "lines.right.kind"] == "double")
        #expect(lines?[path: "lines.top.width"] == "0.12mm", "누르지 않은 변이 바뀌었다")
        #expect(bench.value("cell.format", "set.fill") == "#FFEECC")
        #expect(bench.session.undo())
        try bench.pick(.cells("r2c1:r3c2"))
        #expect(try bench.session.properties(of: "cell.border").details?[path: "lines.left.width"] == "0.12mm" && bench.value("cell.format", "set.fill") == "none")
    }

    @Test("테두리 창은 지금 선으로 열리고, 굵기만 바꿔도 켜진 변에 입으며 나머지는 변마다 있던 대로다", arguments: [DialogID.cellBorder, .paraBorder])
    func penStartsFromLine(id: DialogID) throws {
        let isCell = id == .cellBorder
        let bench = try Bench.report(isCell ? .cells("r2c1:r3c2") : .text(Report.body, 0, 5))
        let (name, path) = isCell ? ("cell.border", "lines") : ("para.format", "set.border")
        func now(_ own: String) throws -> JSONValue? { try isCell ? bench.session.properties(of: name).details?[path: "\(path).\(own)"] : bench.value(name, "\(path).\(own)") }
        let (first, hand) = try open(id, in: bench)
        if !isCell { try hand.set("선을 그을 변/왼쪽"); try hand.set("선을 그을 변/위") }
        try hand.set("선택한 변에 바로 적용")
        try hand.set("선 종류", "두 줄")
        try hand.set("선 색", "#ff0000")
        try hand.set("선을 그을 변/왼쪽")
        first.confirm()
        #expect(try now("left.kind") == "double" && now("top.kind") == "solid")
        let (second, again) = try open(id, in: bench)
        #expect(again.shown("선 종류") == "두 줄" && again.shown("굵기") == "0.12 mm")
        try again.set("굵기", "0.5 mm")
        second.confirm()
        #expect(try now("left.kind") == "double" && now("left.width") == "0.5mm" && now("left.color") == "#FF0000")
        #expect(try now("top.kind") == "solid" && now("top.width") == "0.5mm" && now("top.color") == "#000000")
        if !isCell { #expect(try now("right") == "none", "꺼진 변이 켜졌다") }
    }

    @Test("테두리 그림에서 변과 대각선을 눌러 켜고 끈다")
    func pressPicture() throws {
        let bench = try Bench.report(.cells("r2c1:r3c2"))
        let (dialog, hand) = try open(.cellBorder, in: bench)
        func every(_ view: NSView) -> [NSView] { [view] + view.subviews.flatMap(every) }
        let picture = try #require(every(dialog.view).first { $0.toolTip?.hasPrefix("변이나 대각선을") == true })
        func press(_ x: CGFloat, _ y: CGFloat) throws {
            let at = picture.convert(NSPoint(x: picture.bounds.width * x, y: picture.bounds.height * y), to: nil)
            picture.mouseDown(with: try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: at, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
        }
        try press(0.3, 0.3)
        #expect(hand.shown("대각선 ＼") == "켬" && hand.shown("대각선 ／") == "끔")
        try press(0.3, 0.7)
        #expect(hand.shown("대각선 ／") == "켬")
        try press(0.12, 0.3)
        #expect(hand.shown("왼쪽") == "끔" && hand.shown("오른쪽") == "켬")
    }

    @Test("테두리가 서로 다른 문단들도 굵기만 바꾸면 종류는 저마다 남고, 선이 없는 문단에는 긋지 않는다")
    func mixedParagraphs() throws {
        let bench = try Bench.report(.caret("s1/p3@0"))
        func line(_ at: String, _ border: JSONValue) throws { try bench.session.run([EngineOperation("para.format", ["from": .string(at), "to": .string(at), "set": ["border": border]])]) }
        try line("s1/p3", ["left": ["kind": "dash"], "top": ["kind": "solid"]])
        try line("s1/p4", ["left": ["kind": "double"]])
        try bench.pick(.span("s1/p3@0", "s1/p4@1"))
        let (dialog, hand) = try open(.paraBorder, in: bench)
        try hand.set("굵기", "0.5 mm")
        dialog.confirm()
        for (at, kind) in [("s1/p3", "dash"), ("s1/p4", "double")] as [(String, JSONValue)] {
            try bench.pick(.caret("\(at)@0"))
            #expect(bench.value("para.format", "set.border.left.kind") == kind && bench.value("para.format", "set.border.left.width") == "0.5mm", "\(at)")
        }
        #expect(bench.value("para.format", "set.border.top") == "none")
    }

    @Test("줄마다 선이 달라 섞인 변도 굵기만 바꾸면 종류는 저마다 남는다")
    func mixedEdge() throws {
        let bench = try Bench.report(.cells("r2c1"))
        try bench.session.run([EngineOperation("cell.border", ["table": .string(Report.table), "cells": "r2c1", "edges": ["left"], "line": ["kind": "dash"]])])
        try bench.pick(.cells("r2c1:r3c1"))
        let (dialog, hand) = try open(.cellBorder, in: bench)
        try hand.set("굵기", "0.4 mm")
        dialog.confirm()
        for (cell, kind) in [("r2c1", "dash"), ("r3c1", "solid")] as [(String, JSONValue)] {
            try bench.pick(.cells(cell))
            let own = try bench.session.properties(of: "cell.border").details
            #expect(own?[path: "lines.left.kind"] == kind && own?[path: "lines.left.width"] == "0.4mm", "\(cell)")
        }
    }

    @Test("칸 안에서 만드는 표는 글과 함께 흐르고, 본문에서는 쪽을 넘으면 나뉜다", arguments: [true, false])
    func newTableInside(inside: Bool) throws {
        let bench = try Bench.report(.caret(inside ? "\(Report.table)/r2c1/p1" : "s1/p5@0"))
        let (create, _) = try open(.createTable, in: bench)
        create.confirm()
        let table = try #require(bench.session.context?.table)
        #expect(table.hasPrefix(Report.table) == inside)
        #expect(bench.session.flowsWithText(table) == inside)
    }

    @Test("표 만들기, 줄·칸 추가와 지우기, 셀 나누기")
    func tables() throws {
        let bench = try Bench.report(.caret("s1/p5@0"))
        let (create, first) = try open(.createTable, in: bench)
        #expect(first.shown("줄") == "3" && first.shown("칸") == "4")
        try first.set("줄", "2")
        try first.set("너비", "직접 지정")
        try first.set("값", "90")
        try first.set("높이", "직접 지정")
        try first.set("값", "40", 1)
        create.confirm()
        let table = try #require(bench.session.context?.table)
        #expect(bench.session.size(ofTable: table)! == (2, 4))
        #expect(bench.value("table.resize", "width") == "255.12pt" && bench.value("table.resize", "height") == "113.38pt" || bench.value("table.resize", "height") == "113.4pt", "\(bench.value("table.resize", "height") ?? "")")
        // 새 표의 첫 칸에 커서가 있다.
        let (insert, second) = try open(.insertLines, in: bench)
        try second.set("오른쪽에 칸")
        try second.set("개수", "2")
        insert.confirm()
        #expect(bench.session.size(ofTable: table)! == (2, 6))
        let (split, third) = try open(.splitCell, in: bench)
        try third.set("칸 수", "3")
        split.confirm()
        #expect(bench.session.size(ofTable: table)! == (2, 8))
        let (delete, _) = try open(.deleteLines, in: bench)
        delete.confirm()
        // 나눈 줄이 없어지면 그 줄만 쓰던 칸막이도 없어진다.
        #expect(bench.session.size(ofTable: table)! == (1, 6))
        for _ in 0..<3 { #expect(bench.session.undo()) }
        #expect(bench.session.size(ofTable: table)! == (2, 4))
        #expect(bench.session.undo())
        #expect(bench.session.size(ofTable: "s1/p5/t1") == nil, "표를 만든 것도 한 번에 되돌려진다")
    }

    @Test("합친 뒤 나누기는 되돌리기 한 번이다")
    func mergeAndSplit() throws {
        let bench = try Bench.report(.cells("r2c1:r3c2"))
        let (dialog, hand) = try open(.splitCell, in: bench)
        try hand.set("선택한 셀을 합친 후 나누기")
        try hand.set("칸 수", "3")
        dialog.confirm()
        #expect(bench.window.dialog == nil, "\(Hand(view: dialog.view).view.stops.count)")
        #expect(bench.session.size(ofTable: Report.table)!.columns > 4 || bench.session.size(ofTable: Report.table)!.rows < 4)
        #expect(bench.session.undo())
        #expect(bench.session.size(ofTable: Report.table)! == (3, 4))
        #expect(bench.session.paragraphs.contains { $0.text == "진행" })
    }

    @Test("그림을 골라 넣는다")
    func insertPicture() throws {
        let bench = try Bench.report(.caret("s1/p5@0"))
        let url = try temporaryFolder().appending(path: "그림.png")
        try #require(Data(base64Encoded: Report.png)).write(to: url)
        let (dialog, hand) = try open(.insertPicture, in: bench)
        dialog.confirm()
        #expect(bench.window.dialog != nil, "그림을 고르지 않으면 넣지 않고 말한다")
        try #require(dialog.view.form.descendant(PictureChooser.self)).use(url)
        try hand.set("캡션", "새 그림")
        dialog.confirm()
        #expect(bench.session.context?.object?.kind == "picture" || bench.session.geometry(ofPage: 0)!.objects.filter { $0.kind == "picture" }.count >= 1)
        #expect(bench.session.paragraphs.contains { $0.text.contains("새 그림") })
        #expect(bench.session.undo() && !bench.session.paragraphs.contains { $0.text.contains("새 그림") })
    }

    @Test("비율을 풀면 한쪽 크기만 바뀐다")
    func freeRatio() throws {
        let bench = try Bench.report(.object(Report.picture))
        let (dialog, hand) = try open(.object, in: bench)
        try hand.set("가로세로 비율 지키기")
        try hand.set("너비", "60")
        dialog.confirm()
        // 25mm = 70.87pt
        #expect(bench.value("object.resize", "width") == "170.08pt" && bench.value("object.resize", "height") == "70.87pt")
    }

    @Test("문서 전체와 여기부터의 편집 용지")
    func pageSetupScopes() throws {
        let bench = try Bench.report(.caret("s1/p5@0"))
        let (dialog, hand) = try open(.pageSetup, in: bench)
        try hand.set("위쪽", "30")
        try hand.set("범위", "여기부터 새 구역으로")
        dialog.confirm()
        #expect(bench.session.place?.section == 2)
        #expect(bench.value("page.setup", "set.top") == "85.04pt")
        try bench.pick(.caret("s1/p1@0"))
        #expect(bench.value("page.setup", "set.top") == "56.68pt", "앞 구역은 그대로다")
        let (whole, fields) = try open(.pageSetup, in: bench)
        try fields.set("왼쪽", "20")
        try fields.set("범위", "문서 전체")
        whole.confirm()
        try bench.pick(.caret("s2/p1@0"))
        #expect(bench.value("page.setup", "set.left") == "56.69pt" && bench.value("page.setup", "set.top") == "85.04pt")
        #expect(bench.session.undo() && bench.session.undo() && bench.session.statistics?.sections == 1)
    }

    @Test("머리말·꼬리말을 만들면 커서가 그 안으로 간다. 표 칸에서도 그 표가 놓인 문단에 단다", arguments: [DialogCase.Place.text, .cells])
    func headerFooter(place: DialogCase.Place) throws {
        let bench = try Bench.report(pick(place))
        let (dialog, hand) = try open(.headerFooter, in: bench, tab: 1)
        #expect(dialog.view.confirm.title == "만들기" && dialog.view.shownExtras.isEmpty, "꼬리말은 아직 없다: \(dialog.view.shownExtras)")
        try hand.set("글", "계획안")
        try hand.set("쪽 번호 / 전체")
        #expect(hand.shown("글") == "계획안 {page} / {pages}")
        dialog.confirm()
        #expect(bench.session.place?.from.contains("/h") == true)
        #expect(bench.session.paragraphText.hasPrefix("계획안"))
        #expect(bench.session.undo() && !bench.session.paragraphs.contains { $0.text.hasPrefix("계획안") })
    }

    /// 보고서의 머리말은 첫 문단에 달려 있다. 뒤쪽에서 창을 연다.
    private func onSecondPage(_ change: [EngineOperation] = []) throws -> (bench: Bench, texts: () -> [String]) {
        let bench = try Bench.report()
        try bench.session.run([EngineOperation("page.break", ["at": "s1/p8"])] + change)
        bench.page.refresh(contentChanged: true)
        try bench.pick(.caret("s1/p9@0"))
        #expect(bench.window.state.engine.page == 2)
        return (bench, { bench.session.paragraphs.filter { $0.at.contains("/h") }.map { "\($0.at) \($0.text)" } })
    }

    @Test("앞쪽 문단에 달린 머리말을 찾아 글을 채워 보이고, 그대로 확인하면 문서도 그대로다")
    func knownHeader() throws {
        let (bench, texts) = try onSecondPage()
        let (before, recorded) = (texts(), bench.session.recorded)
        let (dialog, hand) = try open(.headerFooter, in: bench)
        #expect(hand.shown("글") == "사업 추진 계획" && dialog.view.confirm.title == "바꾸기" && dialog.view.shownExtras == ["직접 편집", "지우기"])
        dialog.confirm()
        #expect(bench.window.dialog == nil && bench.session.recorded == recorded && texts() == before)
        let (again, other) = try open(.headerFooter, in: bench)
        try other.set("글", "고친 머리말")
        again.confirm()
        #expect(texts() == before.map { $0.replacing("사업 추진 계획", with: "고친 머리말") }, "새로 달지 않고 있던 것을 바꾼다: \(texts())")
        try bench.pick(.caret(String(before[0].split(separator: " ")[0])))
        #expect(bench.value("para.format", "set.alignment") == "right", "정렬이 남는다")
    }

    @Test("로고가 든 머리말은 창을 열어 바로 확인해도, 어디를 눌러도 로고가 남는다")
    func richHeader() throws {
        let logo = EngineOperation("picture.insert", ["at": "s1/p1/h1/p1", "data": .string(Report.png), "width": "20mm", "height": "10mm"])
        let (bench, _) = try onSecondPage([logo])
        func pictures() -> Int { bench.session.summary?.objects["picture"] ?? 0 }
        let count = pictures()
        #expect(count == 2)
        let (dialog, hand) = try open(.headerFooter, in: bench)
        #expect(dialog.view.confirm.title == "직접 편집" && dialog.view.shownExtras == ["지우기"])
        #expect(dialog.view.form.descendants(TextBox.self).allSatisfy { !$0.isEnabled } && dialog.view.form.descendants(PushButton.self).allSatisfy { !$0.isEnabled })
        try Screen.shoot(dialog.view, "대화상자-로고가 든 머리말")
        #expect(Screen.faults(in: dialog.view).isEmpty)
        dialog.confirm()
        #expect(bench.window.dialog == nil && bench.session.place?.to.hasPrefix("s1/p1/h1/") == true && bench.session.caret.page == 1, "보던 쪽의 머리말로 들어간다")
        #expect(pictures() == count)
        // 홀수 쪽의 것은 따로 있는 머리말이라 새로 만든다.
        try bench.pick(.caret("s1/p9@0"))
        let (odd, other) = try open(.headerFooter, in: bench)
        try other.set("적용할 쪽", "홀수 쪽")
        #expect(odd.view.confirm.title == "만들기")
        try other.set("글", "홀수")
        odd.confirm()
        #expect(pictures() == count)
        _ = hand
    }

    @Test("뒤쪽에서 머리말을 고치다가 꼬리말을 새로 만들면 보고 있는 쪽부터 쓰인다")
    func newFooterFromHeader() throws {
        let (bench, _) = try onSecondPage()
        let (dialog, _) = try open(.headerFooter, in: bench)
        try #require(dialog.view.stops.compactMap { $0 as? PushButton }.first { $0.title == "직접 편집" }).press()
        bench.window.refreshNow()
        #expect(bench.session.place?.to.hasPrefix("s1/p1/h1/") == true && bench.window.state.engine.page == 2)
        let (again, hand) = try open(.headerFooter, in: bench, tab: 1)
        try hand.set("글", "둘째 쪽부터")
        again.confirm()
        let footers = { (page: Int) in bench.session.runningTexts(onPage: page, at: "s1/p1").filter { $0.kind == .footer }.compactMap(\.text) }
        #expect(footers(0).isEmpty && footers(1) == ["둘째 쪽부터"], "\(footers(0)) \(footers(1))")
    }

    @Test("표지처럼 머리말을 감춘 쪽에서 바로 확인해도 머리말의 글이 남는다")
    func hiddenHeader() throws {
        let bench = try Bench.report()
        try bench.session.run([EngineOperation("page.hide", ["at": "s1/p1", "header": true])])
        bench.page.refresh(contentChanged: true)
        try bench.pick(.caret("s1/p1@8"))
        let before = bench.session.paragraphs.map(\.text)
        let (dialog, hand) = try open(.headerFooter, in: bench)
        #expect(dialog.view.confirm.title == "바꾸기" && hand.shown("글") == "사업 추진 계획")
        #expect(dialog.view.form.descendants(NSTextField.self).contains { $0.stringValue.contains("이 쪽에는 보이지 않습니다") })
        dialog.confirm()
        #expect(bench.window.dialog == nil && bench.session.paragraphs.map(\.text) == before)
    }

    @Test("놓일 쪽을 바꾸면 그 쪽에 있는 것의 글이 채워지고, 친 글은 남는다")
    func switchingPages() throws {
        let bench = try Bench.report()
        try bench.session.run([EngineOperation("page.header", ["at": "s1/p1", "text": "홀수글", "pages": "odd"]), EngineOperation("page.header", ["at": "s1/p1", "text": "짝수글", "pages": "even", "alignment": "center"])])
        bench.page.refresh(contentChanged: true)
        try bench.pick(.caret("s1/p1@10"))
        let (dialog, hand) = try open(.headerFooter, in: bench)
        #expect(hand.shown("글") == "홀수글", "1쪽에 쓰이는 것")
        try hand.set("적용할 쪽", "짝수 쪽")
        #expect(hand.shown("글") == "짝수글" && hand.shown("가운데") == "켬" && dialog.view.confirm.title == "바꾸기")
        dialog.confirm()
        #expect(bench.session.paragraphs.contains { $0.text == "짝수글" } && bench.session.paragraphs.contains { $0.text == "홀수글" })
        let (again, other) = try open(.headerFooter, in: bench)
        try other.set("글", "내가 친 글")
        try other.set("적용할 쪽", "짝수 쪽")
        #expect(other.shown("글") == "내가 친 글")
        again.close()
    }

    @Test("머리말과 꼬리말에 모두 쓰고 확인하면 둘 다 한 번에 들어간다")
    func bothTabs() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.headerFooter, in: bench)
        try hand.set("글", "새 머리말")
        dialog.view.select(1)
        try hand.set("글", "새 꼬리말")
        dialog.confirm()
        let texts = bench.session.paragraphs.map(\.text)
        #expect(texts.contains("새 머리말") && texts.contains("새 꼬리말") && bench.session.paragraphText == "새 꼬리말")
        #expect(bench.session.undo() && !bench.session.paragraphs.contains { $0.text.hasPrefix("새 ") })
    }

    @Test("머리말을 지우면 그 머리말만 없어지고 한 번에 되돌려진다")
    func deletingHeader() throws {
        let (bench, texts) = try onSecondPage()
        let before = texts()
        let (dialog, _) = try open(.headerFooter, in: bench)
        try #require(dialog.view.stops.compactMap { $0 as? PushButton }.first { $0.title == "지우기" }).press()
        #expect(bench.window.dialog == nil && texts().isEmpty)
        #expect(bench.session.undo() && texts() == before)
    }

    @Test("확장 탭에서도 밑줄과 취소선과 그림자를 켜고 끈다")
    func linesFromTheSecondTab() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.charShape, in: bench, tab: 1)
        #expect(hand.shown("밑줄") == "없음")
        try hand.set("밑줄", "물결")
        try hand.set("밑줄 위치", "위")
        try hand.set("취소선", "두 줄")
        try hand.set("그림자 넣기")
        dialog.confirm()
        #expect(bench.value("char.format", "set.underline") == ["kind": "wave", "place": "above", "color": "#000000"])
        #expect(bench.value("char.format", "set.strike.kind") == "double" && bench.value("char.format", "set.shadow.x") == 10)
        let (again, second) = try open(.charShape, in: bench, tab: 1)
        try second.set("밑줄", "없음")
        again.confirm()
        #expect(bench.value("char.format", "set.underline") == "none" && bench.value("char.format", "set.strike.kind") == "double")
    }

    @Test("첫 줄은 종류와 양수로 고치고, 음수를 쳐도 내어쓰기로 안다")
    func firstLine() throws {
        let bench = try Bench.report()
        /// 창을 열어 보인 것을 적어 두고 하나를 고쳐 확인한다.
        func change(_ name: String, _ new: String) throws -> [String?] {
            let (dialog, hand) = try open(.paraShape, in: bench)
            let shown = [hand.shown("첫 줄의 종류"), hand.shown("첫 줄")]
            try hand.set(name, new)
            dialog.confirm()
            return shown + [bench.value("para.format", "set.indent")?.string]
        }
        #expect(try change("첫 줄", "20") == ["보통", "0 pt", "20pt"])
        #expect(try change("첫 줄의 종류", "내어쓰기") == ["들여쓰기", "20 pt", "-20pt"])
        #expect(try change("첫 줄", "15") == ["내어쓰기", "20 pt", "-15pt"])
        #expect(try change("첫 줄의 종류", "보통") == ["내어쓰기", "15 pt", "0pt"])
        #expect(try change("첫 줄", "-8") == ["보통", "0 pt", "-8pt"])
    }

    @Test("A4의 길이는 297mm로 보이고, 손대지 않으면 문서의 값은 그대로다")
    func namedPaper() throws {
        let bench = try Bench.report()
        let before = bench.value("page.setup", "set.height")
        let (dialog, hand) = try open(.pageSetup, in: bench)
        #expect(hand.shown("너비") == "210 mm" && hand.shown("길이") == "297 mm")
        try hand.set("위쪽", "30")
        dialog.confirm()
        #expect(bench.value("page.setup", "set.height") == before && before?.length(in: .millimeter).map { abs($0 - 297) > 0.001 } == true)
    }

    @Test("쪽 번호와 새 번호, 감추기")
    func pageNumbers() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.pageNumber, in: bench)
        try hand.set("쪽 번호 위치", "바깥쪽 위")
        try hand.set("번호", "I, II, III")
        #expect(hand.shown("이 쪽의 번호") == "앞에서 이어서")
        try hand.set("이 쪽의 번호", "새 번호로 시작")
        try hand.set("이 쪽의 번호 새 번호", "5")
        dialog.confirm()
        #expect(bench.value("page.number", "place") == ["edge": "top", "align": "outside"] && bench.value("page.number", "number") == "roman_capital")
        #expect(bench.session.printedNumbers.first == "V")
        // 다시 열면 지금 설정이 보이고, 되물릴 수 있다. 전에는 넣기만 하고 없앨 길이 없었다.
        let (again, second) = try open(.pageNumber, in: bench)
        #expect(second.shown("이 쪽의 번호") == "새 번호로 시작" && second.shown("이 쪽의 번호 새 번호") == "5")
        try second.set("이 쪽의 번호", "새 번호로 시작")
        #expect(second.shown("이 쪽의 번호 새 번호") == "5", "다시 골라도 그대로다")
        try second.set("이 쪽의 번호", "앞에서 이어서")
        again.confirm()
        #expect(bench.session.printedNumbers.first == "I")
        #expect(bench.session.undo() && bench.session.undo() && bench.value("page.number", "place") == "none")
        // 한 쪽에 새 번호가 둘이면 '앞에서 이어서'가 둘 다 없앤다.
        try bench.session.run([
            EngineOperation("page.number", ["at": "s1/p1"]), EngineOperation("number.restart", ["at": "s1/p1", "kind": "page", "number": 5]), EngineOperation("number.restart", ["at": "s1/p3", "kind": "page", "number": 7]),
        ])
        bench.page.refresh(contentChanged: true)
        #expect(bench.session.printedNumbers.first == "7")
        let (both, third) = try open(.pageNumber, in: bench)
        try third.set("이 쪽의 번호", "앞에서 이어서")
        both.confirm()
        #expect(bench.session.printedNumbers.first == "1")
        #expect(bench.session.undo() && bench.session.printedNumbers.first == "7", "한 번에 되돌려진다")
        #expect(bench.session.undo())
        let (hide, other) = try open(.hide, in: bench)
        try other.set("머리말")
        hide.confirm()
        #expect(bench.window.dialog == nil && bench.session.state?.canRedo == false)
        #expect(bench.session.undo())
    }

    @Test("스타일을 추가하고 고치고 지운다")
    func styles() throws {
        let bench = try Bench.report(.text("s1/p1", 0, 3))
        func press(_ title: String, _ prepare: (Hand) throws -> Void) throws {
            let (dialog, hand) = try open(.styles, in: bench)
            try prepare(hand)
            let button = try #require(dialog.view.stops.compactMap { $0 as? PushButton }.first { $0.title == title })
            button.press()
            #expect(bench.window.dialog == nil, "\(title)이 끝나지 않았다")
        }
        try press("지금 모양으로 만들기") { try $0.set("새 스타일의 이름", "큰 제목") }
        #expect(bench.session.styles.last { $0.name == "큰 제목" }?.size == "20pt")
        try bench.pick(.text("s1/p3", 0, 3))
        try press("지금 모양으로 고치기") { try $0.set("스타일", "큰 제목") }
        #expect(bench.session.styles.last { $0.name == "큰 제목" }?.size == "10pt")
        try press("지우기") { try $0.set("스타일", "큰 제목") }
        #expect(!bench.session.styles.contains { $0.name == "큰 제목" })
        for _ in 0..<3 { #expect(bench.session.undo()) }
        #expect(!bench.session.styles.contains { $0.name == "큰 제목" })
    }

    @Test("새 스타일의 이름을 치고 누르는 Return은 만들기고, 목록을 두 번 누르면 입힌다")
    func styleReturn() throws {
        let bench = try Bench.report(.text("s1/p1", 0, 3))
        let (dialog, hand) = try open(.styles, in: bench)
        let box = try #require(dialog.view.form.descendants(TextBox.self).first)
        #expect(box.control(box.input, textView: NSTextView(), doCommandBy: #selector(NSResponder.insertNewline(_:))))
        #expect(dialog.view.model.problem?.contains("이름을 입력") == true && bench.window.dialog === dialog)
        try hand.set("새 스타일의 이름", "큰 제목")
        let count = bench.session.styles.count
        _ = box.control(box.input, textView: NSTextView(), doCommandBy: #selector(NSResponder.insertNewline(_:)))
        #expect(bench.window.dialog == nil && bench.session.styles.count == count + 1)
        try bench.pick(.text("s1/p3", 0, 3))
        let (_, other) = try open(.styles, in: bench)
        try other.set("스타일", "큰 제목")
        let grid = try #require(bench.window.dialog?.view.form.descendants(PickGrid.self).first)
        grid.onOpen?()
        #expect(bench.window.dialog == nil && bench.window.stateNow.style == "큰 제목")
    }

    @Test("번호 모양과 시작 번호, 번호 없애기")
    func numbering() throws {
        let bench = try Bench.report(.span("s1/p11@0", "s1/p13@2"))
        bench.window.present(.numbering)
        let dialog = try #require(bench.window.dialog)
        let hand = Hand(view: dialog.view)
        #expect(dialog.view.model.tab == 1, "번호가 있는 문단이면 문단 번호 탭으로 열린다")
        #expect(hand.shown("시작 번호") == "1" && hand.shown("수준") == "1")
        try hand.set("번호 모양", "①, ㉮, ⓐ")
        try hand.set("시작 번호", "3")
        dialog.confirm()
        #expect(bench.value("list.number", "start") == 3 && bench.value("list.number", "levels")?.array?.first == ["format": "^1", "number": "circled_digit"])
        let (again, _) = try open(.numbering, in: bench)
        try #require(again.view.stops.compactMap { $0 as? PushButton }.first { $0.title == "글머리표·번호 제거" }).press()
        #expect(bench.session.formats?.list == "none")
        #expect(bench.session.undo() && bench.session.undo() && bench.value("list.number", "start") == 1)
    }

    @Test("찾아 바꾸기: 하나씩, 모두, 모양까지")
    func replacing() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        let (dialog, hand) = try open(.replace, in: bench)
        try hand.set("찾을 말", "문서")
        try hand.set("바꿀 말", "글월")
        func press(_ title: String) throws { try #require(dialog.view.stops.compactMap { $0 as? PushButton }.first { $0.title == title }).press() }
        try press("다음 찾기")
        #expect((bench.session.paragraphText as NSString).substring(with: bench.session.paragraphSelection) == "문서")
        try press("바꾸고 다음")
        #expect(bench.session.paragraphs.filter { $0.text.contains("글월") }.count == 1)
        dialog.view.select(1)
        try hand.set("진하게", "", 1)
        try press("모두 바꾸기")
        #expect(!bench.session.paragraphs.contains { $0.text.contains("문서") })
        #expect(try bench.session.findNext(["text": "글월", "char": ["bold": true]]))
        #expect(bench.session.undo() && bench.session.paragraphs.contains { $0.text.contains("문서") }, "모두 바꾸기는 되돌리기 한 번이다")
    }

    /// 찾아 바꾸기 창과, 거기서 단추를 누르는 손
    private func replacing(_ bench: Bench) throws -> (dialog: DialogController, hand: Hand, press: (String) throws -> Void, note: () -> String?) {
        let (dialog, hand) = try open(.replace, in: bench)
        let press = { (title: String) throws in try #require(dialog.view.stops.compactMap { $0 as? PushButton }.first { $0.title == title }, "\(title) 단추가 없다").press() }
        return (dialog, hand, press, { dialog.view.model.note })
    }

    @Test("찾아 바꾸기에서 Return은 다음 찾기다. 문서를 바꾸지 않고 창도 남는다")
    func returnFindsNext() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        let (dialog, hand, _, _) = try replacing(bench)
        try hand.set("찾을 말", "문서")
        let recorded = bench.session.recorded
        let box = try #require(dialog.view.form.descendant(TextBox.self)).input
        dialog.view.window?.makeFirstResponder(box)
        #expect(dialog.view.confirm.keyEquivalent == "\r" && dialog.view.confirm.title == "다음 찾기")
        #expect(dialog.view.stops.compactMap { $0 as? PushButton }.filter { !$0.keyEquivalent.isEmpty }.count == 2, "키가 있는 단추는 다음 찾기와 닫기뿐이다")
        var places: [String] = []
        for _ in 0..<2 {
            dialog.confirm()
            places.append(try #require(bench.session.place).from)
        }
        #expect(Set(places).count == 2, "거듭 누르면 다음 것으로 간다")
        #expect(bench.session.recorded == recorded, "문서를 고쳤다")
        #expect(bench.window.dialog === dialog)
        #expect(box.currentEditor() != nil, "초점이 찾을 말에 남아야 고쳐 치고 다시 누를 수 있다")
        dialog.close()
    }

    @Test("바꿀 말이 비면 이름이 모두 지우기고, 몇 곳인지 말한 뒤 창을 닫지 않는다")
    func erasing() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        let (dialog, hand, press, note) = try replacing(bench)
        let every = { bench.session.paragraphs.map(\.text).joined(separator: "\n") }
        let count = every().components(separatedBy: "문서").count - 1
        #expect(count > 1)
        try hand.set("찾을 말", "문서")
        try hand.set("바꿀 말", "글월")
        try press("모두 바꾸기")
        #expect(note() == "\(count)곳을 바꿨습니다" && bench.window.workspace.status.message?.text == note())
        #expect(bench.window.dialog === dialog)
        try hand.set("찾을 말", "글월")
        #expect(note() == nil, "칸을 고치면 앞의 결과는 지운다")
        try hand.set("바꿀 말", "")
        #expect(dialog.view.stops.contains { ($0 as? PushButton)?.title == "지우고 다음" })
        try press("모두 지우기")
        #expect(note() == "\(count)곳을 지웠습니다" && !every().contains("글월"))
        dialog.close()
    }

    @Test("찾아 바꾸기의 상태마다 글이 잘리거나 겹치지 않는다")
    func replacingLooks() throws {
        for (name, appearance) in Screen.appearances {
            let bench = try Bench.report(.caret("s1/p1@0"))
            let (dialog, hand, press, _) = try replacing(bench)
            dialog.view.appearance = NSAppearance(named: appearance)
            var height: CGFloat?
            func shoot(_ state: String) throws {
                dialog.view.setFrameSize(dialog.view.fittingSize)
                #expect(height == nil || height == dialog.view.frame.height, "말이 뜨면 단추가 밀려난다")
                height = dialog.view.frame.height
                #expect(Screen.faults(in: dialog.view).isEmpty, "\(state)")
                try Screen.shoot(dialog.view, "찾아 바꾸기-\(state)-\(name)")
            }
            #expect(dialog.view.stops.contains { ($0 as? PushButton)?.title == "모두 바꾸기" }, "찾을 말도 없는데 지우겠다고 한다")
            try shoot("처음")
            try hand.set("찾을 말", "문서")
            try hand.set("바꿀 말", "글월")
            try press("모두 바꾸기")
            try shoot("바꾼 뒤")
            try press("다음 찾기")
            try shoot("못 찾음")
            try hand.set("찾을 말", "추진 배경")
            try press("바꾸고 다음")
            try press("바꾸고 다음")
            #expect(dialog.view.model.problem == nil && dialog.view.model.note == "마지막 곳까지 바꿨습니다")
            dialog.close()
        }
    }

    @Test("바꿀 말을 쳤다가 지우고 모양만 고르면 글은 남는다")
    func shapeOnly() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        let (dialog, hand, press, _) = try replacing(bench)
        try hand.set("찾을 말", "문서")
        try hand.set("바꿀 말", "글")
        try hand.set("바꿀 말", "")
        dialog.view.select(1)
        try hand.set("진하게", "", 1)
        let before = bench.session.paragraphs.map(\.text)
        try press("모두 바꾸기")
        #expect(bench.session.paragraphs.map(\.text) == before)
        #expect(try bench.session.findNext(["text": "문서", "char": ["bold": true]]))
        dialog.close()
    }

    @Test("고른 곳에서만 바꾼 뒤 다시 누르면, 밀린 자리의 다른 글을 바꾸지 않는다")
    func selectionOnce() throws {
        let bench = try Bench.report(.span("s1/p3@0", "s1/p3@12"))
        let (dialog, hand, press, _) = try replacing(bench)
        try hand.set("찾을 말", "우리")
        try hand.set("바꿀 말", "")
        try hand.set("선택 부분에서만")
        try press("모두 지우기")
        let after = bench.session.paragraphs.map(\.text)
        // "문서" 바로 뒤의 "를"은 고르지 않은 글이다. 앞에서 두 글자를 지워 낡은 주소 안으로 밀려 들어왔다.
        try hand.set("찾을 말", "를")
        try press("모두 지우기")
        #expect(bench.session.paragraphs.map(\.text) == after)
        #expect(dialog.view.model.problem?.contains("먼저 본문에서 바꿀 부분을") == true)
        dialog.close()
        // 다음 찾기로 고른 것이 옮겨 가면, 앞서 고른 곳이 아니라 화면에 골라져 보이는 것만 바꾼다.
        try bench.pick(.span("s1/p3@0", "s1/p3@12"))
        let (moved, second, push, _) = try replacing(bench)
        try second.set("찾을 말", "문서")
        try push("다음 찾기")
        try push("다음 찾기")
        try second.set("선택 부분에서만")
        try push("모두 지우기")
        let count = { (texts: [String]) in texts.joined().components(separatedBy: "문서").count - 1 }
        #expect(count(bench.session.paragraphs.map(\.text)) == count(after) - 1 && moved.view.model.note == "1곳을 지웠습니다")
        moved.close()
    }

    @Test("문서 정보는 지금 문서의 통계를 보인다")
    func information() throws {
        let bench = try Bench.report()
        let (dialog, _) = try open(.information, in: bench)
        let texts = dialog.view.form.descendants(NSTextField.self).map(\.stringValue)
        let own = try #require(bench.session.statistics)
        #expect(texts.contains("\(own.characters.formatted())자") && texts.contains("한글 문서(hwpx)") && texts.contains { $0.contains("표 1") })
        dialog.close()
    }

    @Test("문자표, 찾아가기, 암호")
    func others() throws {
        let bench = try Bench.report(.caret("s1/p3@0"))
        let (characters, hand) = try open(.characters, in: bench)
        try hand.set("글자", "REFERENCE MARK")
        try hand.set("추가")
        characters.confirm()
        #expect(bench.session.paragraphText.hasPrefix("※"))
        let (goTo, fields) = try open(.goTo, in: bench)
        #expect(fields.shown("쪽") == "1")
        goTo.confirm()
        #expect(bench.window.dialog == nil)
        let (password, secrets) = try open(.password, in: bench)
        try secrets.set("새 암호", "abc123")
        try secrets.set("암호 확인", "abc124")
        password.confirm()
        #expect(bench.window.dialog != nil && bench.session.summary?.protection == nil)
        try secrets.set("암호 확인", "abc123")
        password.confirm()
        #expect(bench.window.dialog == nil && bench.session.summary?.protection == "password")
    }

    @Test("엔진이 받지 않으면 까닭이 대화상자 안에 보이고 문서는 그대로다")
    func refused() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.numbering, in: bench)
        try hand.set("다른 글머리표", "두 글자")
        dialog.confirm()
        #expect(bench.window.dialog != nil)
        #expect(dialog.view.descendants(NSTextField.self).contains { !$0.isHidden && $0.textColor == Palette.danger && !$0.stringValue.isEmpty })
        #expect(bench.session.formats?.list == "none")
        dialog.close()
    }

    // MARK: 화면

    /// 무엇을 고르고 열어야 칸이 차는가
    private func place(for id: DialogID) -> Bench.Pick {
        switch id {
        case .table, .cellBorder, .splitCell, .insertLines, .deleteLines: .cells("r2c1:r3c2")
        case .object: .object(Report.picture)
        case .numbering: .span("s1/p11@0", "s1/p13@2")
        default: .text(Report.body, 0, 5)
        }
    }

    @Test("모든 대화상자의 모든 탭이 잘리거나 겹치지 않고, 키보드로 돌고, 이름이 있다", arguments: DialogID.allCases)
    func faces(id: DialogID) throws {
        let bench = try Bench.report(place(for: id))
        if let at = [DialogID.editHyperlink: FieldTests.link, .editClickHere: FieldTests.click, .editBookmark: FieldTests.mark][id] {
            try FieldTests.addFields(to: bench.session)
            try bench.pick(.caret(at))
        }
        let (dialog, _) = try open(id, in: bench)
        let own = dialog.view
        for index in 0..<own.tabCount {
            own.select(index)
            #expect(Screen.faults(in: own).isEmpty, "\(id) \(index): \(Screen.faults(in: own))")
            let stops = own.stops
            #expect(Set(stops.map(ObjectIdentifier.init)).count == stops.count)
            for stop in stops where (stop as? NSControl)?.isEnabled ?? true { #expect(stop.acceptsFirstResponder, "\(id) \(index): \(type(of: stop))에 초점이 가지 않는다") }
            for stop in stops { #expect(stop.accessibilityLabel()?.isEmpty == false || stop.accessibilityTitle()?.isEmpty == false, "\(id) \(index): \(type(of: stop))의 이름이 없다") }
            var seen: Set<ObjectIdentifier> = []
            var here: NSView? = stops.first
            while let view = here, seen.insert(ObjectIdentifier(view)).inserted { here = view.nextKeyView }
            #expect(seen.isSuperset(of: stops.map(ObjectIdentifier.init)), "\(id) \(index): Tab으로 돌 때 빠진 칸이 있다")
            for (look, appearance) in Screen.appearances {
                own.appearance = NSAppearance(named: appearance)
                try Screen.shoot(own, "대화상자-\(id.rawValue)-\(index + 1)-\(look)")
            }
        }
        #expect(own.confirm.keyEquivalent == "\r" && own.cancel.keyEquivalent == "\u{1b}")
        dialog.close()
    }
}
