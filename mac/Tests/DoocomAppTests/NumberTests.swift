import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 대화상자의 수 칸은 어느 것이든 받지 못한 값을 말없이 고치지 않는다.
@MainActor
struct NumberTests {
    /// 무엇을 고르고 열고, 어떤 칸을 켜야 수 칸이 모두 켜지는가
    private static func pick(_ id: DialogID) -> Bench.Pick {
        switch id {
        case .table, .cellBorder, .splitCell, .insertLines, .deleteLines: .cells("r2c1:r3c2")
        case .object: .object(Report.box)
        case .numbering: .span("s1/p11@0", "s1/p13@2")
        default: .text(Report.body, 0, 5)
        }
    }

    private static func prepare(_ id: DialogID, _ hand: Hand) throws {
        switch id {
        case .tabs: try hand.set("탭 추가")
        case .createTable: try hand.set("너비", "직접 정하기"); try hand.set("높이", "직접 정하기")
        case .columns: try hand.set("개수", "2")
        case .pageNumber: try hand.set("이 쪽의 번호", "새 번호로 시작")
        default: break
        }
    }

    private func said(_ dialog: DialogController) -> [String] { dialog.view.descendants(NSTextField.self).filter { !$0.isHidden && $0.textColor == Palette.danger }.map(\.stringValue) }

    private func enter(_ text: String, _ field: NumberField) {
        field.input.stringValue = text
        field.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
    }

    private func numbers(_ dialog: DialogController) -> [NumberField] { dialog.view.form.descendants(NumberField.self).filter { !$0.isHiddenOrHasHiddenAncestor && $0.isEnabled } }

    @Test("모든 대화상자의 모든 수 칸이 읽지 못한 글과 넘친 수를 그 칸의 이름으로 말하고 앞의 값을 지킨다", arguments: [
        DialogID.charShape, .paraShape, .tabs, .paraBorder, .numbering, .createTable, .table, .splitCell, .insertLines, .object, .pageSetup, .section, .columns, .pageNumber, .noteShape, .replace, .goTo,
    ])
    func everyNumber(id: DialogID) throws {
        let bench = try Bench.report(Self.pick(id))
        if id == .noteShape { bench.window.run(EngineCall(.noteFormat, with: ["kind": "footnote", "set": ["line_length": ["length": "50mm"]]])) }
        bench.window.present(id)
        let dialog = try #require(bench.window.dialog)
        var seen = 0
        for tab in 0..<dialog.view.tabCount {
            dialog.view.select(tab)
            if tab == 0 { try Self.prepare(id, Hand(view: dialog.view)) }
            for index in numbers(dialog).indices {
                // 칸을 다시 만드는 대화상자가 있어 그때마다 찾는다.
                let name = numbers(dialog)[index].input.accessibilityLabel() ?? ""
                for typed in ["엉뚱한 말", "99999999", "-99999999"] {
                    let field = numbers(dialog)[index]
                    let before = field.input.stringValue
                    enter(typed, field)
                    #expect(said(dialog).count == 1 && said(dialog)[0].hasPrefix("“\(name)”에"), "\(id) \(name) \(typed): \(said(dialog))")
                    #expect(numbers(dialog)[index].input.stringValue == before, "\(id) \(name) \(typed)")
                }
                seen += 1
            }
        }
        #expect(seen > 0)
    }

    @Test("줄 간격의 다른 종류와 글자 단위도 마찬가지다")
    func lineSpacingKinds() throws {
        let bench = try Bench.report(.text(Report.title, 0, 3))
        bench.window.present(.paraShape)
        let dialog = try #require(bench.window.dialog)
        let hand = Hand(view: dialog.view)
        try hand.set("줄 간격 종류", "고정 값")
        let points = try #require(numbers(dialog).first { $0.input.accessibilityLabel() == "줄 간격" })
        enter("5000", points)
        #expect(said(dialog).first?.contains("1000 pt") == true)
        // 제목은 20pt라 두 글자는 40pt다.
        enter("2글자", points)
        #expect(points.input.stringValue == "40 pt")
        dialog.close()
        bench.window.present(.tabs)
        let tabs = try #require(bench.window.dialog)
        try Hand(view: tabs.view).set("탭 추가")
        enter("3글자", try #require(numbers(tabs).first))
        #expect(numbers(tabs).first?.input.stringValue == "60 pt")
    }

    @Test("고쳐 넣거나 다른 것을 고치면 빨간 글이 바로 지워진다")
    func clearing() throws {
        let bench = try Bench.report()
        bench.window.present(.charShape)
        let dialog = try #require(bench.window.dialog)
        func field(_ name: String) throws -> NumberField { try #require(numbers(dialog).first { $0.input.accessibilityLabel() == name }) }
        enter("999", try field("장평"))
        enter("엉뚱한 말", try field("자간"))
        #expect(said(dialog).first?.hasPrefix("“자간”") == true)
        // 손대지 않고 지나간 칸은 남이 말한 까닭을 지우지 않는다.
        let size = try field("크기")
        size.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
        #expect(said(dialog).first?.hasPrefix("“자간”") == true)
        enter("5", try field("자간"))
        #expect(said(dialog).isEmpty)
        enter("120", try field("장평"))
        #expect(said(dialog).isEmpty)
        // 앞의 값과 같은 수로 고쳐도 지워진다.
        enter("999", try field("장평"))
        enter("120%", try field("장평"))
        #expect(said(dialog).isEmpty)
        dialog.close()
        // 엔진이나 대화상자가 거절한 까닭도 고치기 시작하면 지워진다.
        bench.window.present(.bookmark)
        let bookmark = try #require(bench.window.dialog)
        bookmark.confirm()
        #expect(said(bookmark) == ["책갈피의 이름을 넣어 주세요"])
        try Hand(view: bookmark.view).set("이름", "새 이름")
        #expect(said(bookmark).isEmpty)
    }

    @Test("탭을 추가하면 새 칸들에도 Tab으로 간다")
    func addedStops() throws {
        let bench = try Bench.report()
        bench.window.present(.tabs)
        let dialog = try #require(bench.window.dialog)
        for _ in 0..<2 { try Hand(view: dialog.view).set("탭 추가") }
        let fields = numbers(dialog).map(\.input)
        #expect(fields.count == 2)
        var reached: Set<ObjectIdentifier> = []
        var here: NSView? = dialog.view.stops.first
        while let view = here, reached.insert(ObjectIdentifier(view)).inserted { here = view.nextKeyView }
        for field in fields { #expect(reached.contains(ObjectIdentifier(field))) }
        #expect(reached.contains(ObjectIdentifier(dialog.view.confirm)))
        #expect(dialog.view.stops.allSatisfy { $0.window != nil || $0.isDescendant(of: dialog.view) }, "없앤 칸이 남지 않는다")
    }
}
