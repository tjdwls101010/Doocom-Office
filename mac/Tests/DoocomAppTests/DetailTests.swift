import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 그림으로만 확인해 두었던 작은 것들
@MainActor
struct DetailTests {
    private func picture(_ id: CommandID) throws -> NSBitmapImageRep {
        let view = NSImageView(image: try #require(CommandTable[id].icon).image(points: 26))
        view.frame = CGRect(x: 0, y: 0, width: 40, height: 40)
        view.appearance = NSAppearance(named: .aqua)
        return try Screen.shoot(view, "그림-\(id.name)", scale: 2)
    }

    /// 뚜렷이 그려진 점인가
    private func ink(_ image: NSBitmapImageRep) -> [[Bool]] {
        (0..<image.pixelsHigh).map { y in
            (0..<image.pixelsWide).map { x in
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { return false }
                return color.alphaComponent * (1 - color.brightnessComponent) > 0.35 || color.alphaComponent * color.saturationComponent > 0.35
            }
        }
    }

    @Test("글자 도구의 외곽선과 그림자는 이웃한 도구와도 서로도 다르고, 글자를 네모에 가두지 않는다")
    func letterIcons() throws {
        let ids = ["char.outline", "char.shadow", "char.bold", "char.italic", "char.shape", "insert.character"] as [CommandID]
        let pictures = try ids.map { ink(try picture($0)) }
        for one in ids.indices {
            for other in ids.indices where other > one {
                let count = zip(pictures[one].joined(), pictures[other].joined()).filter { $0 != $1 }.count
                #expect(count > 100, "\(ids[one])와 \(ids[other])의 그림이 같아 보인다: \(count)")
            }
        }
        for (id, rows) in zip(ids, pictures).prefix(2) {
            let drawn = rows.indices.filter { rows[$0].contains(true) }
            let columns = rows[0].indices.filter { x in rows.contains { $0[x] } }
            let (top, bottom, left, right) = (try #require(drawn.first), try #require(drawn.last), try #require(columns.first), try #require(columns.last))
            // 네모면 네 변이 모두 거의 이어진 선이다.
            let sides = [top, bottom].map { y in Double(rows[y].filter { $0 }.count) / Double(right - left + 1) } + [left, right].map { x in Double(rows.filter { $0[x] }.count) / Double(bottom - top + 1) }
            #expect(sides.min()! < 0.5, "\(id): \(sides)")
        }
    }

    @Test("용지 방향의 단추에는 이름이 보이고, 고르면 그 방향이 된다")
    func paperDirection() throws {
        let bench = try Bench.report()
        bench.window.present(.pageSetup)
        let dialog = try #require(bench.window.dialog)
        let buttons = dialog.view.form.descendants(ToolButton.self).filter { ["세로", "가로"].contains($0.title) }
        #expect(buttons.map(\.title) == ["세로", "가로"] && buttons.allSatisfy { $0.look == .named })
        try Hand(view: dialog.view).set("가로")
        dialog.confirm()
        bench.settle()
        let paper = try #require(bench.window.state.paper)
        #expect(paper.width > paper.height)
    }

    @Test("수식의 캡션은 수식의 번호로 시작하고, 대화상자가 말한 것과 같다")
    func equationCaption() throws {
        let bench = Bench(try EngineSession(opening: fixture("equation.hwpx")))
        let object = try #require(bench.session.geometry(ofPage: 0)?.objects.first { $0.kind == "equation" })
        try bench.pick(.object(object.object))
        bench.window.present(.object)
        let dialog = try #require(bench.window.dialog)
        dialog.view.select(1)
        #expect(dialog.view.descendants(NSTextField.self).contains { $0.stringValue.contains("“수식 1”") })
        let hand = Hand(view: dialog.view)
        try hand.set("캡션의 자리", "아래")
        try hand.set("글", "근의 공식")
        dialog.confirm()
        #expect(bench.window.dialog == nil)
        try bench.pick(.caret("\(object.object)/caption/p1@0"))
        #expect(bench.session.paragraphText.hasPrefix("수식 ") && bench.session.paragraphText.hasSuffix(" 근의 공식"), "\(bench.session.paragraphText)")
    }

    @Test("스타일의 긴 이름은 목록의 칸 안에서 줄임표로 끝난다")
    func longStyleName() throws {
        let bench = try Bench.report(.text("s1/p1", 0, 3))
        let long = String(repeating: "가", count: 60)
        bench.window.run(EngineCall(.styleCreate, with: ["name": .string(long), "char": ["size": "20pt"]]))
        // 고르지 않은 줄로 본다. 고른 줄은 바탕이 칠해져 있다.
        try bench.pick(.text(Report.body, 0, 5))
        bench.window.present(.styles)
        let dialog = try #require(bench.window.dialog)
        let grid = try #require(dialog.view.form.descendant(PickGrid.self))
        // 어두운 화면에서는 칸의 테두리도 글자처럼 밝다.
        grid.appearance = NSAppearance(named: .aqua)
        let index = try #require(bench.session.styles.firstIndex { $0.name == long })
        let row = ink(try Screen.shoot(grid, "스타일-긴 이름", scale: 2))
        let height = row.count / bench.session.styles.count
        let cell = row[(index * height)..<((index + 1) * height)].map { $0 }
        let columns = cell[0].indices.filter { x in cell.contains { $0[x] } }
        let right = try #require(columns.last)
        #expect(right < cell[0].count - 8, "칸의 끝까지 그렸다")
        // 줄임표는 낮은 점이고, 잘린 글자는 글자의 높이대로다.
        let tail = cell.indices.filter { y in cell[y][(right - 6)...right].contains(true) }
        #expect(try #require(tail.last) - (try #require(tail.first)) < 8, "글자의 가운데가 잘렸다: \(tail)")
    }

    @Test("한글 3.x 문서는 어떻게 하면 열 수 있는지 말한다")
    func oldFormat() throws {
        let file = try temporaryFolder().appending(path: "옛 문서.hwp")
        try Data("HWP Document File V3.00 \u{1a}".utf8).write(to: file)
        #expect { try EngineSession(opening: file) } throws: {
            $0.localizedDescription == "한글 3.x 문서는 아직 열지 못합니다. 한컴오피스에서 hwp나 hwpx로 다시 저장하면 열 수 있습니다"
        }
    }
}
