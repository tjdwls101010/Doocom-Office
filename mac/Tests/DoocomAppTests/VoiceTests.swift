import AppKit
import Testing
@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 화면을 읽어 주는 기능에 전하는 말. 기능을 켜지 않고, 알리는 길 하나를 바꿔 무엇을 말했는지 본다.
@MainActor
@Suite(.serialized)
struct VoiceTests {
    private func hearing(_ work: @MainActor (@MainActor () -> [String]) throws -> Void) throws {
        let (listening, post) = (Announcer.isListening, Announcer.post)
        defer { (Announcer.isListening, Announcer.post) = (listening, post) }
        var heard: [String] = []
        Announcer.isListening = { true }
        Announcer.post = { text, _ in heard.append(text) }
        try work {
            defer { heard = [] }
            return heard
        }
    }

    private func key(_ code: UInt16) throws -> NSEvent { try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: code)) }

    @Test("⌘K는 찾은 수와 고른 줄의 이름, 쓸 수 없는 까닭, 단축키를 말한다")
    func palette() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        bench.resize(CGSize(width: 1240, height: 760))
        try hearing { heard in
            let palette = bench.window.workspace.openPalette(host: bench.window)
            _ = heard()
            palette.search("셀 합치기")
            let said = heard()
            #expect(said.count == 1 && said[0].contains("개, 셀 합치기") && said[0].contains("셀 블록을 설정하면"), "\(said)")
            palette.search("진하게")
            #expect(heard().first?.contains("⌘B") == true)
            _ = palette.box.onKey?(#selector(NSResponder.moveDown(_:)))
            #expect(heard().count == 1)
            palette.search("없는기능이름")
            #expect(heard() == ["검색 결과가 없습니다. 다른 이름이나 초성으로 검색해 보세요."])
        }
        bench.window.workspace.closePalette()
    }

    @Test("표의 칸에 들어가면 몇 행 몇 열이고 무엇의 칸인지, 셀 블록은 범위를, 개체는 종류를 말한다")
    func cells() throws {
        let bench = try Bench.report(.caret("s1/p3@0"))
        try hearing { heard in
            @MainActor func go(_ pick: Bench.Pick) throws -> [String] {
                _ = heard()
                try bench.pick(pick)
                return heard()
            }
            #expect(try go(.caret("\(Report.table)/r3c3/p1@0")) == ["표, 3행 3열, 개발, 2분기"])
            #expect(try go(.caret("\(Report.table)/r3c3/p1@1")) == [], "같은 칸에서는 말하지 않는다")
            #expect(try go(.caret("\(Report.table)/r2c2/p1@0")) == ["2행 2열, 설계, 1분기"])
            #expect(try go(.cells("r2c1:r3c4")) == ["2행 1열부터 3행 4열까지 선택됨"])
            #expect(try go(.object(Report.picture)) == ["그림 선택됨"])
            _ = try go(.caret("\(Report.table)/r2c2/p1@0"))
            #expect(try go(.caret("s1/p3@0")) == ["표를 벗어남"])
        }
    }

    @Test("찾은 곳의 수와 대화상자의 오류를 말하고, 상태줄의 값에는 지금 알림이 있다")
    func counts() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        bench.resize(CGSize(width: 1240, height: 760))
        try hearing { heard in
            bench.window.perform("edit.find")
            let pane = bench.window.workspace.sidebar.find
            pane.use("문서")
            _ = heard()
            pane.tellCount()
            let said = heard()
            #expect(said.count == 1 && said[0].hasSuffix("곳") && said[0] != "0곳", "\(said)")
            bench.window.present(.charShape)
            let dialog = try #require(bench.window.dialog)
            _ = heard()
            dialog.view.model.tell("“크기”에는 수를 넣어 주세요")
            #expect(heard() == ["“크기”에는 수를 넣어 주세요"])
            dialog.close()
            bench.window.say("저장했습니다")
            #expect(heard().last == "저장했습니다")
            #expect((bench.window.workspace.status.accessibilityValue() as? String)?.hasSuffix("저장했습니다") == true)
        }
    }

    @Test("색에는 이름이 있고, 색표의 칸을 하나씩 내주며, 화살표로 ‘색 없음’과 ‘다른 색…’에 간다")
    func colors() throws {
        for (hex, name) in [("#000000", "검정"), ("#ffffff", "흰색"), ("#7f7f7f", "회색 50%"), ("#ff0000", "빨강"), ("#1f4fa6", "진한 파랑"), ("#d1ffd1", "아주 연한 초록"), ("#660a0a", "아주 진한 빨강")] { #expect(ColorName.of(hex) == name, "\(hex): \(ColorName.of(hex) ?? "")") }
        let names = ColorGrid.colors.compactMap(ColorName.of)
        #expect(Set(names).count == ColorGrid.colors.count, "이름이 같은 색: \(Dictionary(grouping: names) { $0 }.filter { $1.count > 1 }.keys)")
        var chosen: [String] = []
        let grid = ColorGrid(selected: "#ffffff", allowsNone: true) { chosen.append($0) }
        #expect(grid.accessibilityChildren()?.count ?? 0 >= 60)
        try hearing { heard in
            grid.keyDown(with: try key(0x7B))
            #expect(heard() == ["회색 5%"])
            for _ in 0..<6 { grid.keyDown(with: try key(0x7D)) }
            #expect(heard().last == "색 없음")
            grid.keyDown(with: try key(0x24))
            #expect(chosen == ["none"])
            grid.keyDown(with: try key(0x7D))
            grid.keyDown(with: try key(0x7D))
            #expect(heard().last == "다른 색…")
            grid.keyDown(with: try key(0x7E))
            grid.keyDown(with: try key(0x7E))
            grid.keyDown(with: try key(0x24))
            #expect(chosen.count == 2 && chosen[1].hasPrefix("#"))
        }
        let field = ColorField("글자 색") { _ in }
        field.show("#ff0000")
        #expect(field.accessibilityValue() as? String == "빨강")
    }
}
