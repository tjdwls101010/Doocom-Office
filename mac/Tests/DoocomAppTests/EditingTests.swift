import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 본문 위에서 표와 개체를 다루는 일을 진짜 문서에서 한다.
@MainActor
struct EditingTests {
    private var bench: Bench
    private var view: PageView { bench.page }
    private var session: EngineSession { bench.session }

    init() throws {
        bench = try Bench.report(.caret("s1/p3@0"))
        bench.resize(CGSize(width: 1240, height: 900))
    }

    private func mouse(_ type: NSEvent.EventType, _ point: CGPoint, page: Int = 0, _ modifiers: NSEvent.ModifierFlags = [], clicks: Int = 1) throws -> NSEvent {
        let place = view.viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
        return try #require(NSEvent.mouseEvent(
            with: type, location: view.convert(place, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: bench.window.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1
        ))
    }

    private func drag(_ from: CGPoint, _ to: CGPoint, page: Int = 0, _ modifiers: NSEvent.ModifierFlags = []) throws {
        view.mouseDown(with: try mouse(.leftMouseDown, from, page: page, modifiers))
        view.mouseDragged(with: try mouse(.leftMouseDragged, to, page: page, modifiers))
        view.mouseUp(with: try mouse(.leftMouseUp, to, page: page, modifiers))
        bench.window.refreshNow()
    }

    private func press(_ code: UInt16, _ typed: String, _ modifiers: NSEvent.ModifierFlags = []) throws {
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, characters: typed, charactersIgnoringModifiers: typed, isARepeat: false, keyCode: code))
        if !view.performKeyEquivalent(with: event) { view.keyDown(with: event) }
        bench.window.refreshNow()
    }

    private func table() throws -> PageGeometry.Table { try #require(session.geometry(ofPage: 0)?.tables.first { $0.table == Report.table }) }
    private func object(_ address: String) throws -> (page: Int, rect: CGRect) {
        let found = (0..<session.pageCount).lazy.compactMap { page in session.geometry(ofPage: page)?.objects.first { $0.object == address }.map { (page, $0.rect) } }.first
        return try #require(found)
    }

    // MARK: 표

    // MARK: 누른 자리의 뜻

    /// 끌지 않고 누르기만 한다.
    private func click(_ point: CGPoint, page: Int = 0, _ modifiers: NSEvent.ModifierFlags = []) throws {
        view.mouseDown(with: try mouse(.leftMouseDown, point, page: page, modifiers))
        view.mouseUp(with: try mouse(.leftMouseUp, point, page: page, modifiers))
        bench.window.refreshNow()
    }

    private var texts: [String] { session.paragraphs.map(\.text) }

    @Test("칸의 글을 어디로 눌러도 커서가 서고, 옆으로 끌면 글이 골라지며 표는 그대로다", arguments: [1.0, 1.25, 2.0])
    func pressingCellText(zoom: Double) throws {
        view.setZoom(zoom)
        let before = try table()
        let text = try #require(session.areas(from: "\(Report.table)/r1c1/p1@0", to: "\(Report.table)/r1c1/p1@2").first).rect
        for step in 0...40 {
            // 글의 위 끝에서 아래 끝까지 훑는다.
            let y = text.minY + text.height * CGFloat(step) / 40
            try bench.pick(.caret("s1/p3@0"))
            try click(CGPoint(x: text.midX, y: y))
            #expect(session.place?.to.hasPrefix("\(Report.table)/r1c1/p1@") == true, "\(step): \(session.place?.to ?? "")")
            try drag(CGPoint(x: text.minX + 1, y: y), CGPoint(x: text.maxX + 1, y: y + 1))
            #expect(session.context?.selected.kind == .text, "\(step)")
        }
        #expect(try table() == before)
    }

    @Test("경계를 누르기만 하면 커서가 서고, 끌면 경계가 옮겨 간다. 손이 떨린 것은 끈 것이 아니다")
    func pressingBorder() throws {
        let own = try table()
        let border = CGPoint(x: own.columns[1].at, y: (own.rows[1].at + own.rows[2].at) / 2)
        try click(border)
        #expect(session.place?.to.hasPrefix(Report.table + "/r2c") == true, "\(session.place?.to ?? "")")
        let recorded = session.recorded
        try drag(border, CGPoint(x: border.x + 2, y: border.y))
        #expect(try table() == own)
        #expect(session.recorded == recorded)
        try drag(border, CGPoint(x: border.x + 20, y: border.y))
        let after = try table()
        #expect(abs(after.columns[1].at - own.columns[1].at - 20) < 0.1)
        // 오른쪽에 맞춘 숫자는 경계에 바짝 붙는다. 그래도 경계 위는 경계다.
        try session.run([EngineOperation("para.format", ["from": .string("\(Report.table)/r2c1/p1"), "to": .string("\(Report.table)/r2c1/p1"), "set": ["alignment": "right"]])])
        view.refresh(contentChanged: true)
        let line = CGPoint(x: after.columns[1].at, y: border.y)
        guard case .border = Press.at(view.viewRect(PagePlace(page: 0, rect: CGRect(origin: line, size: .zero))).origin, in: view).press else { return #expect(Bool(false), "경계를 잡지 못한다") }
    }

    @Test("경계를 종이 밖으로 끌어도 표는 종이 안에 있다. 글자처럼 취급하는 표는 아래의 줄까지 남는다", arguments: [true, false])
    func borderOnPaper(flows: Bool) throws {
        try session.run([EngineOperation("object.format", ["object": .string(Report.table), "set": ["as_character": .bool(flows)]])])
        view.refresh(contentChanged: true)
        #expect(session.flowsWithText(Report.table) == flows)
        let own = try table()
        let paper = session.pageSize(0)
        let right = CGPoint(x: try #require(own.columns.last).at, y: (own.rows[1].at + own.rows[2].at) / 2)
        try drag(right, CGPoint(x: right.x + 400, y: right.y))
        #expect(try table().rect.maxX <= paper.width + 0.5)
        let now = try table()
        let line = CGPoint(x: (now.columns[0].at + now.columns[1].at) / 2 + 20, y: now.rows[1].at)
        try drag(line, CGPoint(x: line.x, y: line.y + 900))
        // 남은 자리보다 커지면 통째로 다음 쪽에 놓인다.
        let parts = (0..<session.pageCount).flatMap { session.geometry(ofPage: $0)?.tables.filter { $0.table == Report.table } ?? [] }
        #expect(parts.flatMap(\.rows).allSatisfy { $0.at <= paper.height + 0.5 }, "\(parts.map(\.rows))")
        #expect(parts.map(\.rect.height).reduce(0, +) > now.rect.height + 100, "종이 안에서는 늘어난다")
    }

    @Test("⇧누르기로 고른 셀 블록은 누른 채 손이 떨려도 그대로고, 끌면 처음 칸에서 다시 잰다")
    func shiftClickBlock() throws {
        let own = try table()
        func middle(_ row: Int, _ column: Int) -> CGPoint { CGPoint(x: (own.columns[column].at + own.columns[column + 1].at) / 2, y: (own.rows[row].at + own.rows[row + 1].at) / 2) }
        try session.select(from: "\(Report.table)/r1c1/p1@0", to: "\(Report.table)/r1c1/p1@0")
        view.refresh()
        try drag(middle(2, 2), CGPoint(x: middle(2, 2).x + 0.5, y: middle(2, 2).y), [.shift])
        #expect(session.context?.selected.cells == "r1c1:r3c3")
        try session.select(from: "\(Report.table)/r1c1/p1@0", to: "\(Report.table)/r1c1/p1@0")
        view.refresh()
        try drag(middle(2, 2), middle(1, 1), [.shift])
        #expect(session.context?.selected.cells == "r1c1:r2c2")
        // 합친 칸을 눌러도 처음 칸이 남는다.
        try session.run([EngineOperation("cell.merge", ["table": .string(Report.table), "cells": "r2c2:r3c3"])])
        try session.select(from: "\(Report.table)/r1c1/p1@0", to: "\(Report.table)/r1c1/p1@0")
        view.refresh(contentChanged: true)
        try drag(middle(1, 1), CGPoint(x: middle(1, 1).x + 0.5, y: middle(1, 1).y), [.shift])
        #expect(session.context?.selected.cells == "r1c1:r3c3")
    }

    @Test("표의 경계와 개체의 크기를 끄는 동안 값이 보이고, 글자처럼 놓인 개체는 끌 수 있는 것처럼 보이지 않는다")
    func readings() throws {
        let own = try table()
        let border = CGPoint(x: own.columns[1].at, y: own.rows[0].at - 1)
        view.mouseDown(with: try mouse(.leftMouseDown, border, page: 0, []))
        view.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: border.x + 28.35, y: border.y), page: 0, []))
        let width = (own.columns[1].at - own.columns[0].at) / 72 * 25.4 + 10
        #expect(view.handles.reading(in: view) == "너비 \(Measure.short((width / 25.4) * 72)) mm")
        #expect(view.cancelDrag() && view.handles.reading(in: view) == nil)
        // 떠 있는 도형은 잡아 옮긴다.
        let (page, rect) = try object(Report.box)
        try bench.pick(.object(Report.box))
        #expect(Press.at(view.viewRect(PagePlace(page: page, rect: rect)).center, in: view).press == .move(object: Report.box))
        // 글자처럼 놓인 그림은 글과 함께 움직인다.
        let (onPage, area) = try object(Report.picture)
        try bench.session.run([EngineOperation("object.format", ["object": .string(Report.picture), "set": ["as_character": true]])])
        view.refresh(contentChanged: true)
        try bench.pick(.object(Report.picture))
        let now = try object(Report.picture)
        let press = Press.at(view.viewRect(PagePlace(page: now.page, rect: now.rect)).center, in: view).press
        #expect(press == .anchored(object: Report.picture) && press.cursor == .arrow, "\(press)")
        let recorded = session.recorded
        let middle = CGPoint(x: now.rect.midX, y: now.rect.midY)
        view.mouseDown(with: try mouse(.leftMouseDown, middle, page: now.page, []))
        view.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: middle.x + 60, y: middle.y + 40), page: now.page, []))
        #expect(view.handles.preview == now.rect && view.handles.draggingCursor == .operationNotAllowed, "옮겨지는 것처럼 따라오지 않는다")
        view.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: middle.x + 60, y: middle.y + 40), page: now.page, []))
        #expect(session.recorded == recorded && bench.window.workspace.status.message?.text.contains("글과 함께 움직입니다") == true)
        _ = (onPage, area)
    }

    @Test("왼쪽 여백은 한 번 누르면 줄, 두 번은 문단, 끌면 여러 줄이고, ⇧와 함께면 선택을 늘린다")
    func margin() throws {
        let line = { (offset: Int) in try #require(self.session.areas(from: "s1/p3@\(offset)", to: "s1/p3@\(offset + 1)").first).rect }
        let length = try #require(session.paragraphs.first { $0.at == "s1/p3" }).text.utf16.count
        let (first, last) = (try line(2), try line(length - 1))
        #expect(last.minY > first.minY, "두 줄인 문단이다")
        let paper = try #require(session.paper(ofPage: 0))
        let x = paper.left / 2
        #expect(Press.at(view.viewRect(PagePlace(page: 0, rect: CGRect(x: x, y: first.midY, width: 0, height: 0))).origin, in: view).press == .margin)
        #expect(Press.at(view.viewRect(PagePlace(page: 0, rect: CGRect(x: paper.left + 5, y: first.midY, width: 0, height: 0))).origin, in: view).press == .content)
        try click(CGPoint(x: x, y: first.midY))
        let one = try #require(session.place)
        #expect(one.from == "s1/p3@0" && one.to != "s1/p3@\(length)" && one.to != one.from)
        let up = try mouse(.leftMouseDown, CGPoint(x: x, y: last.midY), page: 0, [], clicks: 2)
        view.mouseDown(with: up)
        view.mouseUp(with: up)
        #expect(session.place?.from == "s1/p3@0" && session.place?.to == "s1/p3@\(length)")
        // 둘째 줄에서 위로 끌어도 두 줄이 온전히 골라진다.
        try drag(CGPoint(x: x, y: last.midY), CGPoint(x: x, y: first.midY))
        #expect(session.place?.from == "s1/p3@0" && session.place?.to == "s1/p3@\(length)")
        let next = try #require(session.areas(from: "s1/p5@0", to: "s1/p5@1").first).rect
        try drag(CGPoint(x: x, y: last.midY), CGPoint(x: x, y: next.midY))
        #expect(session.place?.from == one.to && session.place?.to.hasPrefix("s1/p5@") == true, "\(String(describing: session.place))")
        // 고칠 수 없는 문서에서도 복사하려고 고른다.
        try bench.pick(.caret("s1/p3@1"))
        try click(CGPoint(x: x, y: next.midY), [.shift])
        #expect(session.place?.from == "s1/p3@1", "앞의 선택을 늘린다")
        // 두 번 누른 손이 조금 떨려도 문단은 그대로 골라져 있다.
        view.mouseDown(with: up)
        view.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: x + 0.5, y: last.midY), page: 0, []))
        view.mouseUp(with: up)
        #expect(session.place?.from == "s1/p3@0" && session.place?.to == "s1/p3@\(length)", "\(String(describing: session.place))")
        // 끌던 중에 Esc를 누르면 고르기 전으로 돌아가고, 놓은 뒤의 Esc는 끌기와 상관없다.
        try bench.pick(.caret("s1/p5@1"))
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: x, y: first.midY), page: 0, []))
        view.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: x, y: last.midY), page: 0, []))
        #expect(view.cancelDrag() && session.place?.from == "s1/p5@1" && session.place?.to == "s1/p5@1")
        view.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: x, y: last.midY), page: 0, []))
        view.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: x, y: last.midY), page: 0, []))
        #expect(session.place?.from == "s1/p5@1" && !view.cancelDrag())
    }

    @Test("링크 위에 잠깐 머물면 주소와 여는 법이 보이고, ⌘을 누르면 손가락 커서다. 커서는 그대로다")
    func linkHint() throws {
        try session.run([EngineOperation("field.hyperlink", ["from": "s1/p3@3", "to": "s1/p3@5", "kind": "web", "target": "https://example.com/\u{202E}a"])])
        view.refresh(contentChanged: true)
        try bench.pick(.caret("s1/p1@0"))
        let place = session.place
        let link = try #require(session.fields.first { $0.kind == "hyperlink" })
        let start = try #require(Int(link.at.split(separator: "@")[1]))
        let area = try #require(session.areas(from: "s1/p3@\(start + 1)", to: "s1/p3@\(start + 2)").first).rect
        view.mouseMoved(with: try mouse(.mouseMoved, CGPoint(x: area.midX, y: area.midY), page: 0, []))
        #expect(view.hovered?.link.target == link.target && view.hint == nil, "지나가기만 하면 보이지 않는다")
        view.showHint()
        #expect(view.hint == "https://example.com/\\u{202e}a · ⌘누르면 열기", "\(view.hint ?? "")")
        #expect(session.place == place)
        view.mouseMoved(with: try mouse(.mouseMoved, CGPoint(x: area.midX, y: area.midY), page: 0, [.command]))
        #expect(view.hint != nil)
        view.mouseMoved(with: try mouse(.mouseMoved, CGPoint(x: area.midX, y: area.midY + 300), page: 0, []))
        #expect(view.hovered == nil && view.hint == nil)
        // 포인터가 본문을 떠나거나 글이 바뀌면 남지 않는다.
        let onLink = try mouse(.mouseMoved, CGPoint(x: area.midX, y: area.midY), page: 0, [])
        for leave in [{ self.view.mouseExited(with: onLink) }, { self.view.refresh(contentChanged: true) }] {
            view.mouseMoved(with: onLink)
            view.showHint()
            #expect(view.hint != nil)
            leave()
            #expect(view.hint == nil)
        }
    }

    @Test("⌘을 누르고 굴리면 확대하고, 그냥 굴리면 배율은 그대로다")
    func commandScroll() throws {
        func roll(_ by: Int32, _ flags: CGEventFlags) throws {
            let own = try #require(CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: by, wheel2: 0, wheel3: 0))
            own.flags = flags
            view.scrollWheel(with: try #require(NSEvent(cgEvent: own)))
        }
        let zoom = view.zoom
        try roll(3, .maskCommand)
        let larger = view.zoom
        #expect(larger > zoom)
        try roll(-3, .maskCommand)
        #expect(abs(view.zoom - zoom) < 0.01, "굴린 만큼 되돌아온다")
        try roll(3, [])
        #expect(abs(view.zoom - zoom) < 0.01)
    }

    @Test("입력기가 묻는 점의 글자는 커서가 있는 문단의 것만 답하고, 물은 범위의 자리를 준다")
    func lookUp() throws {
        try bench.pick(.caret("s1/p3@0"))
        let window = try #require(view.window)
        func screen(_ at: String, _ offset: Int) throws -> NSPoint {
            let area = try #require(session.areas(from: "\(at)@\(offset)", to: "\(at)@\(offset + 1)").first)
            let rect = view.viewRect(area)
            return window.convertPoint(toScreen: view.convert(CGPoint(x: rect.midX, y: rect.midY), to: nil))
        }
        for offset in [0, 1, 7] { #expect(view.characterIndex(for: try screen("s1/p3", offset)) == offset) }
        #expect(view.characterIndex(for: try screen("s1/p5", 1)) == NSNotFound)
        let rect = view.firstRect(forCharacterRange: NSRange(location: 7, length: 1), actualRange: nil)
        #expect(rect.contains(try screen("s1/p3", 7)))
    }

    @Test("떠 있는 도형을 다음 쪽으로 끌면 그 쪽의 문단에 옮겨 달리고, 고른 채로 남으며, 되돌리기 한 번이다")
    func dragToNextPage() throws {
        try session.run([EngineOperation("page.break", ["at": "s1/p11"])])
        view.refresh(contentChanged: true)
        #expect(session.pageCount == 2)
        let (page, rect) = try object(Report.box)
        #expect(page == 0)
        try bench.pick(.object(Report.box))
        view.setZoom(0.5)
        let start = view.viewRect(PagePlace(page: 0, rect: CGRect(x: rect.midX, y: rect.midY, width: 0, height: 0))).origin
        let end = view.viewRect(PagePlace(page: 1, rect: CGRect(x: rect.midX + 40, y: 300, width: 0, height: 0))).origin
        func event(_ type: NSEvent.EventType, _ at: CGPoint) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(with: type, location: view.convert(at, to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        }
        // 글상자의 안쪽은 글이므로 도형의 몸통을 잡는다.
        view.mouseDown(with: try event(.leftMouseDown, start))
        view.mouseDragged(with: try event(.leftMouseDragged, end))
        #expect(view.handles.landing?.page == 1 && view.handles.reading(in: view) == "2쪽으로")
        view.mouseUp(with: try event(.leftMouseUp, end))
        let moved = try #require(session.geometry(ofPage: 1)?.objects.first { abs($0.rect.width - rect.width) < 0.5 }, "\(bench.window.workspace.status.message?.text ?? "")")
        #expect(abs(moved.rect.midX - rect.midX - 40) < 1.5 && abs(moved.rect.midY - 300) < 1.5, "\(moved.rect)")
        #expect(session.context?.object?.object == moved.object && session.context?.isObjectPicked == true)
        #expect(session.undo())
        view.refresh(contentChanged: true)
        #expect(try object(Report.box).page == 0)
    }

    @Test("붙이기 옵션은 보이는 곳 안에 놓이고, 커서를 옮기거나 스크롤하거나 ⎋를 누르면 사라진다")
    func pasteOptionsLeave() throws {
        let board = FakeBoard()
        view.board = board
        func button() -> PasteOptionsButton? { view.descendant(PasteOptionsButton.self) }
        try bench.pick(.text("s1/p1", 3, 8))
        ClipboardBridge.write(try copied(), to: board)
        let ways: [(String, () throws -> Void)] = [
            ("커서", { self.view.doCommand(by: #selector(NSResponder.moveLeft(_:))) }),
            ("⎋", { self.view.doCommand(by: #selector(NSResponder.cancelOperation(_:))) }),
            ("스크롤", { self.view.scroll(CGPoint(x: 0, y: self.view.visibleRect.minY + 40)) }),
        ]
        for (name, leave) in ways {
            try bench.pick(.caret("s1/p5@0"))
            view.paste(.keep)
            let own = try #require(button(), "\(name)")
            #expect(view.visibleRect.contains(own.frame), "\(name): \(own.frame) / \(view.visibleRect)")
            try leave()
            #expect(button() == nil, "\(name)")
        }
    }

    @Test("셀 블록의 ⌥화살표는 고른 줄과 칸을 1mm씩 바꾸고, 블록이 남아 이어 누를 수 있다. 글에서는 낱말을 건너뛴다")
    func nudgeCells() throws {
        func sizes() throws -> (width: Double, height: Double, whole: Double) {
            let own = try table()
            return (own.columns[2].at - own.columns[1].at, own.rows[2].at - own.rows[1].at, own.rect.width)
        }
        try bench.pick(.cells("r2c2:r2c2"))
        let before = try sizes()
        for _ in 0..<3 { try press(0x7C, "\u{F703}", [.option, .function, .numericPad]) }
        try press(0x7D, "\u{F701}", [.option, .function, .numericPad])
        #expect(session.context?.selected.cells == "r2c2:r2c2" || session.context?.selected.cells == "r2c2", "\(session.context?.selected.cells ?? "")")
        let after = try sizes()
        let step = 72 / 25.4
        #expect(abs(after.width - before.width - 3 * step) < 0.1 && abs(after.height - before.height - step) < 0.1, "\(before) → \(after)")
        #expect(abs(after.whole - before.whole) < 0.1, "안쪽 칸은 옆 칸과 주고받는다")
        for _ in 0..<4 { #expect(session.undo()) }
        view.refresh(contentChanged: true)
        #expect(try abs(sizes().width - before.width) < 0.01)
        // 커서만 있으면 낱말을 옮긴다.
        try session.select(from: "s1/p4@0", to: "s1/p4@0")
        view.refresh()
        try press(0x7C, "\u{F703}", [.option, .function, .numericPad])
        #expect(session.place?.to.hasPrefix("s1/p4@") == true && session.place?.to != "s1/p4@0")
    }

    @Test("낱말과 줄을 지우는 글쇠는 그 사이에 달린 떠 있는 도형을 남기고, 고른 것이면 모두 지운다", arguments: ["deleteWordForward:", "deleteToEndOfLine:", "deleteToEndOfParagraph:", "deleteWordBackward:", "deleteToBeginningOfLine:"])
    func keepFloating(key: String) throws {
        let text = { try #require(self.session.paragraphs.first { $0.at == "s1/p4" }).text.filter { $0 != "\u{FFFC}" } }
        let whole = try text()
        try session.run([EngineOperation("shape.insert", ["at": "s1/p4@2", "kind": "rectangle", "width": "10pt", "height": "10pt", "as_character": false])])
        let shapes = { self.session.geometry(ofPage: 0)?.objects.filter { $0.kind == "rectangle" }.count ?? 0 }
        let before = shapes()
        let isBackward = key.contains("Backward") || key.contains("Beginning")
        try session.select(from: isBackward ? "s1/p4@4" : "s1/p4@1", to: isBackward ? "s1/p4@4" : "s1/p4@1")
        view.refresh()
        view.doCommand(by: Selector(key))
        #expect(try text().count < whole.count && shapes() == before)
        #expect(session.undo())
        try session.select(from: "s1/p4@1", to: "s1/p4@4")
        view.refresh()
        view.doCommand(by: Selector(key))
        #expect(shapes() == before - 1)
    }

    @Test("줄 뒤 지우기는 고른 방향과 상관없이 고른 글부터 지운다", arguments: [true, false])
    func deleteRest(backward: Bool) throws {
        let whole = try #require(session.paragraphs.first { $0.at == "s1/p4" }).text
        try session.select(from: backward ? "s1/p4@3" : "s1/p4@1", to: backward ? "s1/p4@1" : "s1/p4@3")
        view.refresh()
        view.deleteLine(whole: false)
        #expect(session.paragraphs.first { $0.at == "s1/p4" }?.text == String(whole.prefix(1)))
    }

    @Test("끌기는 화면에서 3포인트를 넘어야 시작한다", arguments: [(0.5, 4.0, false), (0.5, 8.0, true), (2.0, 1.0, false), (2.0, 2.0, true)])
    func threshold(zoom: Double, distance: Double, moves: Bool) throws {
        view.setZoom(zoom)
        let (page, rect) = try object(Report.box)
        let middle = CGPoint(x: rect.midX, y: rect.midY)
        try click(middle, page: page)
        try drag(middle, CGPoint(x: middle.x + distance, y: middle.y), page: page)
        let after = try object(Report.box).rect
        #expect((after.minX != rect.minX) == moves)
    }

    @Test("끄는 중에 Esc를 누르면 끌기만 버린다. 놓을 때까지 더 끌어도 글이 골라지지 않는다")
    func escapeWhileDragging() throws {
        let (page, rect) = try object(Report.box)
        let (middle, far) = (CGPoint(x: rect.midX, y: rect.midY), CGPoint(x: rect.midX + 60, y: rect.midY + 30))
        try click(middle, page: page)
        let recorded = session.recorded
        view.mouseDown(with: try mouse(.leftMouseDown, middle, page: page))
        view.mouseDragged(with: try mouse(.leftMouseDragged, far, page: page))
        #expect(view.handles.preview != rect)
        try press(0x35, "\u{1b}")
        #expect(!view.handles.isDragging && session.context?.isObjectPicked == true, "개체는 고른 채다")
        view.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: far.x + 20, y: far.y), page: page))
        view.mouseUp(with: try mouse(.leftMouseUp, far, page: page))
        #expect(session.recorded == recorded && session.context?.isObjectPicked == true)
        #expect(try object(Report.box).rect == rect)
        // 다음 끌기는 다시 된다.
        try drag(middle, CGPoint(x: middle.x + 20, y: middle.y), page: page)
        #expect(session.recorded != recorded)
    }

    @Test("⇧누르기는 경계와 개체 위에서도 선택을 늘리고, 고른 개체의 손잡이에서는 비율을 푼다")
    func shiftPress() throws {
        let own = try table()
        try bench.pick(.caret("\(Report.table)/r2c1/p1@0"))
        try click(CGPoint(x: own.columns[2].at - 1, y: (own.rows[1].at + own.rows[2].at) / 2), .shift)
        #expect(session.context?.selected.cells == "r2c1:r2c2")
        #expect(try table() == own)
        let (page, box) = try object(Report.box)
        try bench.pick(.caret("s1/p8@0"))
        try click(CGPoint(x: box.midX, y: box.midY), page: page, .shift)
        #expect(session.context?.isObjectPicked == false && session.place?.from == "s1/p8@0" && session.hasSelection)
        // 고른 개체의 몸통도 마찬가지다. 손잡이만 먼저다.
        try bench.pick(.object(Report.box))
        #expect(Press.at(view.viewRect(PagePlace(page: page, rect: CGRect(x: box.midX, y: box.midY, width: 0, height: 0))).origin, extending: true, in: view).press == .content)
        // 고른 개체의 모서리
        try bench.pick(.object(Report.box))
        let corner = CGPoint(x: box.maxX, y: box.maxY)
        try drag(corner, CGPoint(x: corner.x + 30, y: corner.y), page: page, .shift)
        let after = try object(Report.box).rect
        #expect(abs(after.width - box.width - 30) < 0.1 && abs(after.height - box.height) < 0.1)
    }

    @Test("떠 있는 개체는 끌어도, 화살표로 옮겨도, 키워도 종이를 벗어나지 않는다")
    func staysOnPaper() throws {
        let paper = CGRect(origin: .zero, size: session.pageSize(0)).insetBy(dx: -0.05, dy: -0.05)
        // 다음 쪽에 닿기 전까지는 이 쪽의 일이다.
        for target in [CGPoint(x: 300, y: 846), CGPoint(x: -400, y: 5), CGPoint(x: 3000, y: 300)] {
            let (page, rect) = try object(Report.box)
            try click(CGPoint(x: rect.midX, y: rect.midY), page: page)
            try drag(CGPoint(x: rect.midX, y: rect.midY), target, page: page)
            let after = try object(Report.box)
            // 본문의 아래 끝을 넘으면 조판이 다음 쪽으로 넘기기도 한다. 어느 쪽이든 종이 안에 다 보여야 한다.
            #expect(paper.contains(after.rect), "\(target): \(after)")
            #expect(abs(after.rect.width - rect.width) < 0.01)
        }
        // 오른쪽 끝에 붙어 있다. 더 밀면 움직이지 않고 까닭을 말한다.
        try bench.pick(.object(Report.box))
        let (page, held) = try object(Report.box)
        #expect(abs(held.maxX - session.pageSize(0).width) < 0.1)
        for _ in 0..<3 { try press(0x7C, "\u{F703}") }
        #expect(try object(Report.box).rect == held)
        #expect(bench.window.workspace.status.message?.text.contains("용지") == true)
        // 막힌 쪽으로 더 끌어도 누르기만 한 것이 되지 않는다.
        try drag(CGPoint(x: held.midX, y: held.midY), CGPoint(x: held.midX + 200, y: held.midY), page: page)
        #expect(session.context?.isObjectPicked == true)
        // 손잡이를 끌어도 종이까지다.
        let corner = CGPoint(x: held.minX, y: held.maxY)
        try drag(corner, CGPoint(x: -500, y: held.maxY + 100), page: page, .shift)
        let grown = try object(Report.box).rect
        #expect(paper.contains(grown) && grown.minX < 0.1 && abs(grown.height - held.height - 100) < 0.1, "\(grown)")
    }

    /// 상자를 용지의 어느 쪽에 맞춰 놓는다.
    private func place(_ align: String, _ offset: String, vertical: String = "start") throws -> (page: Int, rect: CGRect) {
        try session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["horizontal": ["align": .string(align), "from": "paper", "offset": .string(offset)], "vertical": ["align": .string(vertical), "from": "paper", "offset": "100pt"], "wrap": "in_front_of_text"]])])
        view.refresh(contentChanged: true)
        try bench.pick(.object(Report.box))
        return try object(Report.box)
    }

    @Test("⇧화살표로 키워도 종이까지만 커지고, 오른쪽에 맞춘 것은 왼쪽 끝에서 멈춘다", arguments: [("start", "470pt"), ("end", "470pt"), ("center", "0pt")])
    func growsToPaper(align: String, offset: String) throws {
        let width = session.pageSize(0).width
        let before = try place(align, offset).rect
        #expect(before.minX > 0 && before.maxX < width)
        for _ in 0..<(align == "center" ? 200 : 30) { try press(0x7C, "\u{F703}", .shift) }
        let after = try object(Report.box).rect
        #expect(after.minX > -0.1 && after.maxX < width + 0.1 && after.width > before.width + 5, "\(before) → \(after)")
        #expect(bench.window.workspace.status.message?.text == ObjectMove.atEdge)
        // 자리가 남은 쪽으로는 막지 않는다.
        try press(0x7E, "\u{F700}", .shift)
        #expect(try object(Report.box).rect.height < after.height - 2)
    }

    @Test("아래에 맞춘 개체는 위로 커지므로 아래 끝에 붙어 있어도 키울 수 있다")
    func growsUpward() throws {
        let before = try place("start", "100pt", vertical: "end").rect
        try session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["vertical": ["offset": "0pt"]]])])
        view.refresh(contentChanged: true)
        try press(0x7D, "\u{F701}", .shift)
        let after = try object(Report.box).rect
        #expect(after.height > before.height + 2 && abs(after.maxY - session.pageSize(0).height) < 0.1, "\(after)")
    }

    @Test("표 위에 떠 있는 그림을 끌면 그림이 옮겨지고, 글 뒤에 깔린 그림 위에서는 표의 경계가 잡힌다")
    func floatingOverBorder() throws {
        let own = try table()
        let border = CGPoint(x: own.columns[1].at, y: own.rows[1].at + 2)
        for (wrap, isBorder) in [("in_front_of_text", false), ("behind_text", true)] {
            try session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["horizontal": ["align": "start", "from": "paper", "offset": .points(border.x - 30)], "vertical": ["align": "start", "from": "paper", "offset": .points(border.y - 15)], "wrap": .string(wrap)]])])
            view.refresh(contentChanged: true)
            try bench.pick(.caret("s1/p3@0"))
            let at = view.viewRect(PagePlace(page: 0, rect: CGRect(origin: border, size: .zero))).origin
            if case .border = Press.at(at, in: view).press { #expect(isBorder, "\(wrap)") } else { #expect(!isBorder, "\(wrap)") }
        }
    }

    @Test("표에 바짝 붙은 본문의 글도 글이다. 줄여 보아도 그 글을 끌면 표가 바뀌지 않는다", arguments: [0.5, 1.0])
    func textBesideTable(zoom: Double) throws {
        try session.run([EngineOperation("para.format", ["from": "s1/p8", "to": "s1/p8", "set": ["line_spacing": ["percent": 100], "space_before": "0pt"]])])
        view.setZoom(zoom)
        view.refresh(contentChanged: true)
        let before = try table()
        let text = try #require(session.areas(from: "s1/p8@0", to: "s1/p8@5").first).rect
        for step in 0...20 {
            let at = CGPoint(x: text.midX, y: text.minY + text.height * CGFloat(step) / 20)
            let press = Press.at(view.viewRect(PagePlace(page: 0, rect: CGRect(origin: at, size: .zero))).origin, in: view).press
            #expect(!press.isLine && press.once == .content, "\(step)")
        }
        try drag(CGPoint(x: text.minX + 1, y: text.minY + 0.5), CGPoint(x: text.maxX, y: text.minY + 1))
        #expect(try table() == before && session.context?.selected.kind == .text)
    }

    @Test("원래 종이에 걸쳐 있던 개체는 걸친 채로 옮겨진다")
    func keepsOverhang() throws {
        try session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["horizontal": ["align": "start", "from": "paper", "offset": "-20pt"], "vertical": ["align": "start", "from": "paper", "offset": "100pt"], "wrap": "in_front_of_text"]])])
        view.refresh(contentChanged: true)
        let (page, rect) = try object(Report.box)
        #expect(abs(rect.minX + 20) < 0.1)
        try bench.pick(.object(Report.box))
        try drag(CGPoint(x: rect.midX, y: rect.midY), CGPoint(x: rect.midX, y: rect.midY + 30), page: page)
        let after = try object(Report.box).rect
        #expect(abs(after.minX - rect.minX) < 0.1 && abs(after.minY - rect.minY - 30) < 0.1, "\(after)")
    }

    // MARK: 고른 개체와 칸에 글쇠를 칠 때

    @Test("고른 그림에 글과 스페이스와 Return을 쳐도 그림이 남고 까닭을 말한다")
    func typingOverPicture() throws {
        let bench = try Bench.report(.object(Report.picture))
        let before = try bench.snapshot()
        for type in [{ $0.insertText("가", replacementRange: NSRange(location: NSNotFound, length: 0)) }, { $0.insertText(" ", replacementRange: NSRange(location: NSNotFound, length: 0)) }, { $0.doCommand(by: #selector(NSResponder.insertNewline(_:))) }, { $0.setMarkedText("ㄱ", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0)) }] as [(PageView) -> Void] {
            bench.window.say(nil)
            type(bench.page)
            bench.page.finishComposing()
            #expect(bench.window.workspace.status.message?.text == "개체를 선택한 동안에는 글을 입력할 수 없습니다. ⎋를 누르면 글로 돌아갑니다")
            #expect(bench.session.context?.isObjectPicked == true)
        }
        // 입력기가 다른 범위를 바꾸겠다고 해도 고른 것이 풀리지 않는다.
        try bench.pick(.object(Report.picture))
        bench.page.setMarkedText("ㄱ", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: 0, length: 0))
        #expect(bench.session.context?.isObjectPicked == true)
        #expect(Bench.changes(before, try bench.snapshot()).isEmpty)
        #expect(!bench.page.hasMarkedText())
    }

    @Test("고른 개체에서는 어느 지우기 글쇠든 그 개체만 지운다", arguments: ["deleteBackward:", "deleteForward:", "deleteWordBackward:", "deleteWordForward:", "deleteToBeginningOfLine:", "deleteToEndOfLine:", "deleteToEndOfParagraph:", "⌃Y"])
    func deletingPicked(key: String) throws {
        let bench = try Bench.report()
        // 그림의 앞뒤에 글을 두어, 줄이나 낱말을 지우는 글쇠가 옆의 글을 건드리는지 본다.
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p10@0", "text": "앞의 글 "]), EngineOperation("text.insert", ["at": "s1/p10", "text": " 뒤의 글"])])
        bench.page.refresh(contentChanged: true)
        try bench.pick(.object(Report.picture))
        let texts = { bench.session.paragraphs.filter { $0.at == "s1/p10" }.map { $0.text.replacing("\u{FFFC}", with: "") } }
        #expect(texts() == ["앞의 글  뒤의 글"])
        if key == "⌃Y" { bench.page.deleteLine(whole: true) } else { bench.page.doCommand(by: Selector(key)) }
        #expect(texts() == ["앞의 글  뒤의 글"])
        #expect(!(0..<bench.session.pageCount).contains { bench.session.geometry(ofPage: $0)?.objects.contains { $0.kind == "picture" } == true }, "그림이 남았다")
        #expect(bench.session.undo() && bench.session.context != nil)
    }

    @Test("고른 글상자에서 Return은 안의 글로 들어간다")
    func returnEntersBox() throws {
        try session.run([EngineOperation("shape.insert", ["at": "s1/p13", "kind": "text_box", "width": "40mm", "height": "15mm"])])
        view.refresh(contentChanged: true)
        let box = "s1/p13/o1"
        try session.run([EngineOperation("text.insert", ["at": .string("\(box)/p1"), "text": "상자의 글"])])
        view.refresh(contentChanged: true)
        let (page, rect) = try object(box)
        #expect(session.selectObject(onPage: page, at: CGPoint(x: rect.minX + 1, y: rect.midY)))
        let before = session.paragraphs.map(\.text)
        view.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        #expect(session.context?.selected.kind == .caret && session.place?.to == "\(box)/p1@5", "\(String(describing: session.place))")
        #expect(session.paragraphs.map(\.text) == before)
    }

    @Test("칸 하나를 고르고 120을 치면 120이 된다. Return은 그 칸의 글로 들어가고, 여러 칸이면 받지 않는다")
    func typingOverCell() throws {
        let bench = try Bench.report(.cells("r2c2"))
        let cell = { bench.session.paragraphs.first { $0.at == "\(Report.table)/r2c2/p1" }?.text }
        #expect(cell() == "완료")
        for digit in ["1", "2", "0"] { bench.page.insertText(digit, replacementRange: NSRange(location: NSNotFound, length: 0)) }
        #expect(cell() == "120")
        bench.page.undo(nil)
        #expect(cell() == "완료")
        try bench.pick(.cells("r2c2"))
        bench.page.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        #expect(bench.session.context?.selected.kind == .caret && bench.session.place?.to == "\(Report.table)/r2c2/p1@2" && cell() == "완료", "\(String(describing: bench.session.context?.selected)) \(String(describing: bench.session.place))")
        try bench.pick(.cells("r2c1:r2c2"))
        bench.page.insertText("1", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(cell() == "완료" && bench.window.workspace.status.message?.text.hasPrefix("칸을 여러 개 선택한 동안에는 글을 입력할 수 없습니다") == true)
        #expect(bench.session.context?.selected.kind == .cells)
        bench.page.deleteLine(whole: true)
        #expect(cell() == "" && bench.session.paragraphs.first { $0.at == "\(Report.table)/r2c1/p1" }?.text == "", "고른 칸들이 비워진다")
    }

    @Test("칸을 넘어 끌면 셀 블록이 되고, 한 칸 안에서 끌면 글을 고른다")
    func dragCells() throws {
        let own = try table()
        func middle(_ row: Int, _ column: Int) -> CGPoint { CGPoint(x: (own.columns[column].at + own.columns[column + 1].at) / 2, y: (own.rows[row].at + own.rows[row + 1].at) / 2) }
        try drag(middle(1, 0), middle(2, 2))
        #expect(session.context?.selected.cells == "r2c1:r3c3")
        #expect(session.selectionAreas.count == 6, "여섯 칸이 칠해진다")
        // 거꾸로 끌어도 같다.
        try drag(middle(2, 2), middle(1, 0))
        #expect(session.context?.selected.cells == "r2c1:r3c3")
        let area = try #require(session.areas(from: "\(Report.table)/r1c1/p1@0", to: "\(Report.table)/r1c1/p1@2").first).rect
        try drag(CGPoint(x: area.minX + 1, y: area.midY), CGPoint(x: area.maxX, y: area.midY))
        #expect(session.context?.selected.kind == .text)
    }

    /// 표의 글 위를 두 번 누른 채 `to`의 글까지 끈다.
    private func dragWords(from: String, to: String) throws {
        func middle(_ at: String) throws -> (Int, CGPoint) {
            let area = try #require(session.areas(from: "\(at)@0", to: "\(at)@1").first)
            return (area.page, CGPoint(x: area.rect.midX, y: area.rect.midY))
        }
        func event(_ type: NSEvent.EventType, _ at: (Int, CGPoint)) throws -> NSEvent {
            let place = view.viewRect(PagePlace(page: at.0, rect: CGRect(origin: at.1, size: .zero))).origin
            return try #require(NSEvent.mouseEvent(with: type, location: view.convert(place, to: nil), modifierFlags: [], timestamp: 0, windowNumber: bench.window.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: 2, pressure: 1))
        }
        let (start, end) = (try middle(from), try middle(to))
        view.mouseDown(with: try event(.leftMouseDown, start))
        view.mouseDragged(with: try event(.leftMouseDragged, end))
        view.mouseUp(with: try event(.leftMouseUp, end))
        bench.window.refreshNow()
    }

    @Test("안쪽 표에서 두 번 눌러 바깥 표의 다른 칸까지 끌고 지워도 표는 남는다")
    func dragOutOfNestedTable() throws {
        try session.run([EngineOperation("table.create", ["at": .string("\(Report.table)/r2c1/p1"), "rows": 1, "columns": 2, "text": [["가", "나"]]])])
        view.refresh(contentChanged: true)
        try dragWords(from: "\(Report.table)/r2c1/p1/t1/r1c1/p1", to: "\(Report.table)/r2c2/p1")
        #expect(session.context?.selected.cells == "r2c1:r2c2" && session.context?.table == Report.table, "\(String(describing: session.place)) \(String(describing: session.context))")
        view.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        #expect(session.size(ofTable: Report.table)! == (3, 4))
        #expect(session.paragraphs.contains { $0.at.hasPrefix(Report.table) && $0.text == "구분" })
    }

    @Test("칸에서 두 번 눌러 표 뒤의 본문까지 끌면 마지막 낱말도 고른다")
    func dragWordsOutOfTable() throws {
        try dragWords(from: "\(Report.table)/r1c1/p1", to: "s1/p8")
        #expect(session.place?.from == "s1/p7@0" && session.place?.to == "s1/p8@2", "\(String(describing: session.place))")
    }

    @Test("칸 경계를 끌면 그만큼 옮겨지고 표의 너비는 그대로다. 줄 경계는 표를 키운다")
    func borders() throws {
        let before = try table()
        let y = (before.rows[1].at + before.rows[2].at) / 2
        // 10mm = 28.35pt
        try drag(CGPoint(x: before.columns[1].at, y: y), CGPoint(x: before.columns[1].at + 28.35, y: y))
        let after = try table()
        #expect(abs(after.columns[1].at - before.columns[1].at - 28.35) < 0.05)
        #expect(abs(after.columns[4].at - before.columns[4].at) < 0.05 && abs(after.columns[2].at - before.columns[2].at) < 0.05)
        try drag(CGPoint(x: before.columns[0].at + 5, y: after.rows[2].at), CGPoint(x: before.columns[0].at + 5, y: after.rows[2].at + 20))
        #expect(abs(try table().rows[2].at - after.rows[2].at - 20) < 0.05)
        #expect(session.undo() && session.undo())
        #expect(try table() == before)
        // 표의 왼쪽 끝은 경계가 아니다. 끌면 글이나 칸을 고를 뿐이다.
        try drag(CGPoint(x: before.columns[0].at, y: y), CGPoint(x: before.columns[0].at + 15, y: y))
        #expect(try table() == before)
    }

    @Test("커서가 멀리 있어도 표의 경계를 끈 뒤 화면이 튀지 않는다")
    func bordersFarFromCaret() throws {
        try bench.pick(.caret("s1/p1@3"))
        view.setZoom(3)
        let own = try table()
        let y = (own.rows[1].at + own.rows[2].at) / 2
        let border = view.viewRect(PagePlace(page: 0, rect: CGRect(x: own.columns[1].at, y: y, width: 0, height: 0))).origin
        view.scroll(CGPoint(x: 0, y: border.y - 100))
        let shown = view.visibleRect
        #expect(!shown.intersects(view.viewRect(session.caret).insetBy(dx: -1, dy: 0)))
        try drag(CGPoint(x: own.columns[1].at, y: y), CGPoint(x: own.columns[1].at + 20, y: y))
        #expect(abs(try table().columns[1].at - own.columns[1].at - 20) < 0.5)
        #expect(view.visibleRect == shown)
    }

    @Test("F5로 칸을 잡고 화살표로 옮기고 늘리고, 글쇠 하나로 합치고 나눈다")
    func cellBlock() throws {
        try bench.pick(.caret("\(Report.table)/r2c1/p1@0"))
        try press(0x60, "", .function)
        #expect(session.context?.selected.cells == "r2c1:r2c1" || session.context?.selected.cells == "r2c1")
        try press(0x7C, "\u{F703}", .function)
        #expect(session.context?.cells.flatMap(CellSpan.init) == CellSpan(rows: 2...2, columns: 2...2))
        try press(0x7D, "\u{F701}", [.function, .shift])
        #expect(session.context?.cells.flatMap(CellSpan.init) == CellSpan(rows: 2...3, columns: 2...2))
        try press(0x62, "", .function)
        #expect(session.context?.cells.flatMap(CellSpan.init) == CellSpan(rows: 1...3, columns: 2...2), "F7은 칸 전체다")
        try bench.pick(.cells("r2c2:r3c2"))
        try press(0x2E, "ㅡ")
        #expect(session.paragraphs.contains { $0.at.hasPrefix("\(Report.table)/r2c2/") } && !session.paragraphs.contains { $0.at.hasPrefix("\(Report.table)/r3c2/") }, "M이 셀을 합친다")
        #expect(session.undo())
        try bench.pick(.cells("r2c1:r2c2"))
        try press(0x35, "\u{1b}")
        #expect(session.context?.selected.kind == .caret, "⎋로 셀 블록을 푼다")
    }

    @Test("Tab으로 칸을 옮겨 다니고, 마지막 칸에서는 줄이 는다")
    func tabbing() throws {
        try bench.pick(.caret("\(Report.table)/r1c4/p1@0"))
        view.doCommand(by: #selector(NSResponder.insertTab(_:)))
        #expect(session.place?.from.hasPrefix("\(Report.table)/r2c1/") == true)
        view.doCommand(by: #selector(NSResponder.insertBacktab(_:)))
        #expect(session.place?.from.hasPrefix("\(Report.table)/r1c4/") == true)
        try bench.pick(.caret("\(Report.table)/r3c4/p1@0"))
        view.doCommand(by: #selector(NSResponder.insertTab(_:)))
        #expect(session.size(ofTable: Report.table)! == (4, 4) && session.place?.from.hasPrefix("\(Report.table)/r4c1/") == true)
        view.insertText("새 줄", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(session.paragraphText == "새 줄")
        // 표 밖에서는 탭 글자가 들어간다.
        try bench.pick(.caret("s1/p3@0"))
        view.doCommand(by: #selector(NSResponder.insertTab(_:)))
        #expect(session.paragraphText.hasPrefix("\t"))
    }

    @Test("합친 칸이 있어도 Tab은 모든 칸을 한 번씩 지난다")
    func tabbingThroughMergedCells() throws {
        // 첫 칸을 아래로 합치면 둘째 줄은 둘째 칸부터다.
        try session.run([EngineOperation("cell.merge", ["table": .string(Report.table), "cells": "r1c1:r2c1"])])
        try bench.pick(.caret("\(Report.table)/r1c1/p1@0"))
        var seen: [String] = []
        for _ in 0..<10 {
            try press(0x30, "\t")
            seen.append(String(try #require(session.place).from.split(separator: "/")[3]))
        }
        #expect(seen == ["r1c2", "r1c3", "r1c4", "r2c2", "r2c3", "r2c4", "r3c1", "r3c2", "r3c3", "r3c4"])
        for expected in seen.dropLast().reversed() + ["r1c1"] {
            try press(0x30, "\u{19}", .shift)
            #expect(session.place?.from.contains("/\(expected)/") == true)
        }
        // 첫 칸에서 ⇧Tab은 그대로고, ⌥Tab은 칸 안에 탭 글자를 넣는다.
        try press(0x30, "\u{19}", .shift)
        #expect(session.place?.from == "\(Report.table)/r1c1/p1@0")
        try press(0x30, "\t", .option)
        #expect(session.paragraphText.hasPrefix("\t") && session.place?.from == "\(Report.table)/r1c1/p1@1")
    }

    @Test("줄·칸 단추와 표 안의 단축키")
    func tableCommands() throws {
        try bench.pick(.cells("r2c2:r2c2"))
        for (id, size) in [("table.insert.above", (4, 4)), ("table.insert.right", (4, 5)), ("table.delete.column", (4, 4)), ("table.delete.row", (3, 4))] as [(CommandID, (Int, Int))] {
            bench.window.perform(id)
            #expect(session.size(ofTable: Report.table)! == size, "\(id)")
            if id == "table.insert.right" || id == "table.insert.above" { try bench.pick(.cells("r2c3")) }
        }
        try bench.pick(.caret("\(Report.table)/r3c1/p1@0"))
        try press(0x24, "\r", .control)
        #expect(session.size(ofTable: Report.table)! == (4, 4), "표 안의 ⌃↩은 줄 추가다")
        try bench.pick(.caret("\(Report.table)/r2c1/p1@0"))
        bench.window.perform("table.delete")
        #expect(session.size(ofTable: Report.table) == nil)
        #expect(session.undo() && session.size(ofTable: Report.table)! == (4, 4))
    }

    @Test("표를 글로, 글을 표로")
    func tableAndText() throws {
        try bench.pick(.caret("\(Report.table)/r1c1/p1@0"))
        bench.window.perform("table.to-text")
        #expect(session.context?.table == nil && session.paragraphs.contains { $0.text.contains("구분") && $0.text.contains("1분기") })
        #expect(session.undo())
        try bench.pick(.span("s1/p11@0", "s1/p13@3"))
        bench.window.perform("table.from-text")
        #expect(session.paragraphs.contains { $0.at.contains("/t1/") && $0.text == "계획을 세운다" })
        #expect(session.undo())
    }

    // MARK: 개체

    @Test("그림을 눌러 고르고, 손잡이를 끌면 비율을 지켜 커진다")
    func resize() throws {
        let (page, rect) = try object(Report.picture)
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: rect.midX, y: rect.midY), page: page))
        view.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: rect.midX, y: rect.midY), page: page))
        #expect(session.context?.object?.kind == "picture" && session.context?.isObjectPicked == true)
        bench.window.refreshNow()
        try drag(CGPoint(x: rect.maxX, y: rect.maxY), CGPoint(x: rect.maxX + rect.width / 2, y: rect.maxY + 2), page: page)
        let after = try object(Report.picture).rect
        #expect(abs(after.width - rect.width * 1.5) < 0.1 && abs(after.height - rect.height * 1.5) < 0.1)
        #expect(session.undo())
        #expect(abs(try object(Report.picture).rect.width - rect.width) < 0.01)
        #expect(CanvasHandles.resized(CGRect(x: 100, y: 0, width: 200, height: 100), -1, 0, by: CGSize(width: 50, height: 0), isProportional: true) == CGRect(x: 150, y: 0, width: 150, height: 100), "왼쪽을 끌면 오른쪽이 제자리다")
    }

    @Test("도형을 끌면 끈 만큼 옮겨지고, 오른쪽에 맞춘 것도 그렇다", arguments: ["start", "end"])
    func move(align: String) throws {
        try session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["horizontal": ["align": .string(align), "from": "page", "offset": "30pt"], "vertical": ["from": "paragraph", "offset": "10pt"], "wrap": "in_front_of_text"]])])
        view.refresh(contentChanged: true)
        let (page, rect) = try object(Report.box)
        try drag(CGPoint(x: rect.midX, y: rect.midY), CGPoint(x: rect.midX + 25, y: rect.midY + 12), page: page)
        let after = try object(Report.box).rect
        #expect(abs(after.minX - rect.minX - 25) < 0.1 && abs(after.minY - rect.minY - 12) < 0.1, "\(rect) → \(after)")
        // 화살표는 1mm씩 옮긴다.
        try press(0x7C, "\u{F703}", .function)
        #expect(abs(try object(Report.box).rect.minX - after.minX - 72 / 25.4) < 0.1)
        try press(0x7D, "\u{F701}", [.function, .shift])
        #expect(abs(try object(Report.box).rect.height - after.height - 72 / 25.4) < 0.1)
    }

    @Test("고른 글상자의 안쪽을 누르면 그 글에 커서가 선다")
    func enterTextBox() throws {
        try bench.pick(.caret("s1/p5@0"))
        bench.window.perform("insert.textbox")
        let boxes = (0..<session.pageCount).compactMap { page in session.geometry(ofPage: page)?.objects.first { $0.kind == "text_box" }.map { (page: page, object: $0) } }
        let own = try #require(boxes.first)
        let edge = CGPoint(x: own.object.rect.minX + 1, y: own.object.rect.midY)
        try drag(edge, edge, page: own.page)
        #expect(session.context?.isObjectPicked == true)
        let middle = CGPoint(x: own.object.rect.midX, y: own.object.rect.midY)
        try drag(middle, middle, page: own.page)
        #expect(session.context?.selected.kind == .caret && session.place?.from.hasPrefix("\(own.object.object)/") == true, "\(String(describing: session.place))")
        view.insertText("상자", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(session.paragraphText == "상자")
    }

    @Test("글과 함께 고른, 글자처럼 취급하지 않는 개체도 고른 것으로 보인다")
    func floatingInSelection() throws {
        let (page, rect) = try object(Report.box)
        try bench.pick(.span("s1/p9@0", "s1/p10@0"))
        #expect(session.selectionAreas(on: page).contains { $0.rect == rect })
        try bench.pick(.span("s1/p5@0", "s1/p5@4"))
        #expect(!session.selectionAreas(on: page).contains { $0.rect == rect })
    }

    @Test("바탕색이 있는 칸과 채운 도형도 고르면 고른 색이 보인다")
    func highlightOverFill() throws {
        let own = try table()
        let (page, box) = try object(Report.box)
        /// 화면에 그려진 한 점의 색
        func color(_ point: CGPoint, page: Int = 0) throws -> NSColor {
            let scroll = try #require(view.enclosingScrollView)
            let at = view.convert(view.viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin, to: scroll)
            return try #require(try Screen.shoot(scroll, "highlight", scale: 1).colorAt(x: Int(at.x), y: Int(at.y))?.usingColorSpace(.sRGB))
        }
        // 제목 줄의 빈 곳과 도형의 한가운데
        let shaded = CGPoint(x: own.columns[1].at - 6, y: (own.rows[0].at + own.rows[1].at) / 2)
        let middle = CGPoint(x: box.midX, y: box.midY)
        try bench.pick(.caret("s1/p3@0"))
        let plain = (try color(shaded), try color(middle, page: page))
        try bench.pick(.cells("r1c1:r1c2"))
        let cell = try color(shaded)
        try bench.pick(.span("s1/p9@0", "s1/p10@0"))
        let shape = try color(middle, page: page)
        // 고른 색은 붉은빛을 가장 많이 덜어 낸다.
        #expect(cell.redComponent < plain.0.redComponent - 0.1, "\(plain.0) → \(cell)")
        #expect(shape.redComponent < plain.1.redComponent - 0.1, "\(plain.1) → \(shape)")
    }

    @Test("글자처럼 취급하는 그림은 끌리지 않고 까닭을 말한다")
    func anchored() throws {
        let (page, rect) = try object(Report.picture)
        let before = try bench.snapshot()
        try drag(CGPoint(x: rect.midX, y: rect.midY), CGPoint(x: rect.midX + 40, y: rect.midY), page: page)
        try bench.pick(.caret("s1/p3@0"))
        #expect(Bench.changes(before, try bench.snapshot()).isEmpty)
    }

    @Test("크기를 바꿀 수 없는 수식에는 크기 손잡이가 없다")
    func equation() throws {
        let own = Bench(try EngineSession(opening: fixture("equation.hwpx")))
        own.resize(CGSize(width: 1240, height: 900))
        let equation = try #require(own.session.geometry(ofPage: 0)?.objects.first { $0.kind == "equation" })
        #expect(own.session.selectObject(onPage: 0, at: CGPoint(x: equation.rect.midX, y: equation.rect.midY)))
        own.page.refresh()
        own.window.refreshNow()
        let corner = own.page.viewRect(PagePlace(page: 0, rect: CGRect(x: equation.rect.maxX, y: equation.rect.maxY, width: 0, height: 0))).origin
        #expect(own.page.handles.knobs(equation, in: own.page).isEmpty)
        if case .size = Press.at(corner, in: own.page).press { Issue.record("바꿀 수 없는 크기를 잡는다") }
        #expect(own.session.context?.isObjectPicked == true, "고르는 것은 된다")
    }

    @Test("작은 개체는 손잡이를 줄여 그림이 보이고, 안쪽을 잡아 옮길 수 있다", arguments: [("50mm", 8), ("6mm", 4), ("3mm", 1)])
    func knobs(side: String, count: Int) throws {
        try session.run([EngineOperation("object.resize", ["object": .string(Report.box), "width": .string(side), "height": .string(side)])])
        view.refresh(contentChanged: true)
        try bench.pick(.object(Report.box))
        let own = try #require(session.geometry(ofPage: try object(Report.box).page)?.objects.first { $0.object == Report.box })
        #expect(view.handles.knobs(own, in: view).count == count)
        let middle = view.viewRect(PagePlace(page: try object(Report.box).page, rect: own.rect))
        #expect(Press.at(CGPoint(x: middle.midX, y: middle.midY), in: view).press.cursor == .openHand)
        #expect(Press.at(CGPoint(x: middle.maxX + 2, y: middle.maxY + 2), in: view).press == .size(object: Report.box, x: 1, y: 1))
    }

    /// 배포용 문서는 엔진이 고치기를 거절한다. 할 수 없는 일은 시작부터 되는 것처럼 보이지 않아야 한다.
    @Test("고칠 수 없는 문서에서는 끌기와 옮기기를 시작하지 않고, 고르기와 복사와 커서는 그대로다")
    func readOnly() throws {
        view.isEditable = false
        let before = try bench.snapshot()
        let own = try table()
        let y = (own.rows[1].at + own.rows[2].at) / 2
        let border = view.viewRect(PagePlace(page: 0, rect: CGRect(x: own.columns[1].at, y: y, width: 0, height: 0))).origin
        #expect(Press.at(border, in: view).press == .content)
        try drag(CGPoint(x: own.columns[1].at, y: y), CGPoint(x: own.columns[1].at + 28, y: y))
        #expect(try table() == own)
        // 개체는 골라지지만 손잡이가 없고, 화살표는 커서를 옮긴다.
        let (page, rect) = try object(Report.box)
        try drag(CGPoint(x: rect.midX, y: rect.midY), CGPoint(x: rect.midX + 40, y: rect.midY), page: page)
        try bench.pick(.object(Report.box))
        #expect(session.clipboard != nil)
        let picked = try #require(session.geometry(ofPage: page)?.objects.first { $0.object == Report.box })
        #expect(view.handles.knobs(picked, in: view).isEmpty)
        try press(0x7C, "\u{F703}", .function)
        #expect(session.context?.isObjectPicked == false)
        // 마지막 칸의 Tab은 줄을 늘리지 않고, 그 앞의 칸에서는 다음 칸으로 간다.
        try bench.pick(.caret("\(Report.table)/r3c3/p1@0"))
        try press(0x30, "\t")
        #expect(session.place?.from.hasPrefix("\(Report.table)/r3c4/") == true)
        try press(0x30, "\t")
        #expect(session.place?.from.hasPrefix("\(Report.table)/r3c4/") == true)
        #expect(session.size(ofTable: Report.table)! == (3, 4))
        try bench.pick(.caret("s1/p3@0"))
        #expect(Bench.changes(before, try bench.snapshot()).isEmpty)
    }

    @Test("고른 개체를 지우고, 순서와 배치를 단추로 바꾼다")
    func objectCommands() throws {
        try bench.pick(.object(Report.box))
        bench.window.perform("object.behind-text")
        #expect(bench.value("object.format", "set.wrap") == "behind_text")
        bench.window.perform("object.caption")
        #expect(bench.value("object.caption", "caption.side") == "bottom")
        bench.window.perform("object.front")
        bench.window.perform("object.delete")
        #expect(!(0..<session.pageCount).contains { session.geometry(ofPage: $0)?.objects.contains { $0.kind == "rectangle" } == true })
        #expect(session.undo())
        try bench.pick(.object(Report.picture))
        view.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        #expect(!(0..<session.pageCount).contains { session.geometry(ofPage: $0)?.objects.contains { $0.kind == "picture" } == true })
    }

    @Test("글상자와 도형을 넣는다", arguments: [("insert.textbox", "text_box"), ("insert.shape.rectangle", "rectangle"), ("insert.shape.ellipse", "ellipse"), ("insert.shape.line", "line"), ("insert.shape.arc", "arc")])
    func shapes(id: String, kind: String) throws {
        let count = { (0..<session.pageCount).reduce(0) { $0 + (session.geometry(ofPage: $1)?.objects.filter { $0.kind == kind }.count ?? 0) } }
        let before = count()
        bench.window.perform(CommandID(id))
        #expect(count() == before + 1)
        #expect(session.undo() && count() == before)
    }

    @Test("각주와 미주, 쪽·단·구역 나누기")
    func notesAndBreaks() throws {
        for id in ["insert.footnote", "insert.endnote"] as [CommandID] {
            try bench.pick(.caret("s1/p5@3"))
            bench.window.perform(id)
            #expect(session.place?.from.contains("/n") == true, "커서가 주석 안으로 간다")
            view.insertText("주석", replacementRange: NSRange(location: NSNotFound, length: 0))
            #expect(session.paragraphText.contains("주석"))
        }
        try bench.pick(.caret("s1/p5@0"))
        let pages = session.pageCount
        bench.window.perform("page.break.page")
        #expect(session.pageCount == pages + 1)
        bench.window.perform("page.break.section")
        #expect(session.statistics?.sections == 2)
        #expect(session.undo() && session.undo() && session.pageCount == pages)
    }

    // MARK: 맥락 메뉴

    @Test("오른쪽 단추는 눌린 것을 고르고, 거기서 쓸 수 있는 것만 담는다")
    func contextMenu() throws {
        func ids(_ point: CGPoint, page: Int = 0) throws -> [CommandID] {
            let menu = try #require(view.menu(for: try mouse(.rightMouseDown, point, page: page)))
            return menu.items.compactMap { ($0.representedObject as? MenuCommand)?.id }
        }
        let own = try table()
        let cell = try ids(CGPoint(x: own.columns[0].at + 20, y: own.rows[1].at + 6))
        #expect(cell.contains("table.insert.above") && cell.contains("cell.border") && !cell.contains("object.over-text"))
        let (page, rect) = try object(Report.picture)
        let picture = try ids(CGPoint(x: rect.midX, y: rect.midY), page: page)
        #expect(session.context?.object?.kind == "picture" && picture.contains("object.properties") && !picture.contains("cell.merge"))
        let text = try ids(CGPoint(x: 100, y: 130))
        #expect(text.contains("char.shape") && !text.contains("cell.merge"))
        #expect((cell + picture + text).allSatisfy { CommandTable.find($0) != nil })
    }

    // MARK: 복사와 붙이기

    /// 진짜 클립보드 대신 엔진이 준 것을 그대로 붙인다. 사용자의 클립보드를 건드리지 않는다.
    private func copied() throws -> ClipboardContent { try #require(session.clipboard) }

    @Test("복사한 글은 모양까지, 글만으로도, HTML로도 붙는다")
    func paste() throws {
        try bench.pick(.text("s1/p1", 3, 8))
        let content = try copied()
        #expect(content.text == "2026년" && content.html.contains("2026년"))
        let board = PasteboardFake(content)
        for (look, size) in [(ClipboardBridge.Look.keep, "20pt"), (.match, "10pt"), (.text, "10pt")] {
            try bench.pick(.caret("s1/p5@0"))
            bench.window.run(EngineCall(.textPaste, with: try #require(ClipboardBridge.read(board, look: look))))
            #expect(session.paragraphText.hasPrefix("2026년지금까지는") || session.paragraphs.contains { $0.at == "s1/p5" && $0.text.hasPrefix("2026년") }, "\(look)")
            try bench.pick(.text("s1/p5", 0, 5))
            #expect(bench.value("char.format", "set.size") == .string(size), "\(look)")
            #expect(session.undo())
        }
        // 다른 앱에서 온 HTML의 표
        try bench.pick(.caret("s1/p5@0"))
        bench.window.run(EngineCall(.textPaste, with: ["html": "<table><tr><td>가</td><td><b>나</b></td></tr></table>", "text": "가\t나", "style": "keep"]))
        #expect(session.paragraphs.contains { $0.at.contains("/t1/r1c2/") && $0.text == "나" })
        #expect(session.undo())
        // 그림
        bench.window.run(EngineCall(.textPaste, with: ["image": .string(Report.png)]))
        #expect(session.geometry(ofPage: 0)!.objects.filter { $0.kind == "picture" }.count + (session.geometry(ofPage: 1)?.objects.filter { $0.kind == "picture" }.count ?? 0) == 2)
    }

    @Test("붙이기 옵션은 붙였던 것을 다시 붙이고, 바뀐 것이 없으면 뜨지 않는다")
    func pasteOptions() throws {
        let board = FakeBoard()
        let view = bench.window.pageView
        view.board = board
        func button() -> PasteOptionsButton? { view.descendant(PasteOptionsButton.self) }
        try bench.pick(.text("s1/p1", 3, 8))
        ClipboardBridge.write(try copied(), to: board)
        try bench.pick(.caret("s1/p5@0"))
        view.paste(.keep)
        let options = try #require(button())
        // 그사이 다른 앱에서 다른 것을 복사했다.
        board.clear()
        board.put("다른 것", .string)
        options.choose(.text)
        let shown = try #require(session.paragraphs.first { $0.at == "s1/p5" }).text
        #expect(shown.hasPrefix("2026년") && !shown.contains("다른 것"), "\(shown)")
        #expect(session.undo())
        // 고른 글과 똑같은 것을 붙이면 되돌릴 것이 없다. 옵션이 앞의 편집을 되돌리면 안 된다.
        try bench.pick(.text("s1/p1", 3, 8))
        ClipboardBridge.write(try copied(), to: board)
        view.paste(.keep)
        #expect(button() == nil)
        // 고른 칸들에 붙인 것은 다시 붙여도 같은 칸들에 들어간다.
        try bench.pick(.cells("r1c1:r1c2"))
        ClipboardBridge.write(try copied(), to: board)
        try bench.pick(.cells("r3c1:r3c2"))
        view.paste(.keep)
        try #require(button()).choose(.match)
        let texts = Dictionary(uniqueKeysWithValues: session.paragraphs.filter { $0.at.hasPrefix(Report.table) }.map { ($0.at, $0.text) })
        #expect(["r2c1", "r2c2", "r3c1", "r3c2", "r3c3"].map { texts["\(Report.table)/\($0)/p1"] } == ["설계", "완료", "구분", "1분기", "진행"])
    }

    @Test("고른 칸들을 복사해 표로 붙이고, 고른 그림을 복사해 붙인다")
    func pasteCellsAndObjects() throws {
        try bench.pick(.cells("r1c1:r2c2"))
        let cells = PasteboardFake(try copied())
        try bench.pick(.caret("s1/p5@0"))
        bench.window.run(EngineCall(.textPaste, with: try #require(ClipboardBridge.read(cells, look: .keep))))
        #expect(session.paragraphs.contains { $0.at.hasPrefix("s1/p5/t1/r2c1/") && $0.text == "설계" })
        #expect(session.undo())
        try bench.pick(.object(Report.box))
        let box = PasteboardFake(try copied())
        view.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        try bench.pick(.caret("s1/p5@0"))
        bench.window.run(EngineCall(.textPaste, with: try #require(ClipboardBridge.read(box, look: .keep))))
        #expect(session.geometry(ofPage: 0)!.objects.contains { $0.kind == "rectangle" })
    }

    @Test("모양 복사는 글자와 문단의 모양을 옮긴다")
    func copyFormat() throws {
        try bench.pick(.caret("s1/p1@2"))
        // 한컴의 ⌥C는 하나로 둘 다 한다.
        bench.window.perform("edit.format.brush")
        try bench.pick(.text("s1/p5", 0, 5))
        bench.window.perform("edit.format.brush")
        #expect(bench.value("char.format", "set.size") == "20pt" && bench.value("para.format", "set.alignment") == "center")
        #expect(session.undo())
        #expect(bench.value("char.format", "set.size") == "10pt" && bench.value("para.format", "set.alignment") == "justify", "되돌리기 한 번이다")
    }

    @Test("모양 복사와 모양 붙이기는 고른 것이 있어도 저마다의 일을 하고, 다른 창에도 붙인다")
    func formatAcrossWindows() throws {
        try bench.pick(.text("s1/p1", 0, 3))
        let recorded = session.recorded
        for _ in 0..<2 { bench.window.perform("edit.format.copy") }
        #expect(session.recorded == recorded, "고른 채로 복사해도 붙이지 않는다")
        let other = try Bench.report(.text("s1/p5", 0, 5))
        other.window.perform("edit.format.paste")
        #expect(other.value("char.format", "set.size") == "20pt" && other.value("para.format", "set.alignment") == "center")
        #expect(other.window.stateNow.engine.undoName == "모양 붙이기")
        try other.pick(.text("s1/p3", 0, 5))
        other.window.perform("edit.format.paste")
        #expect(other.value("char.format", "set.size") == "20pt", "이어서 여러 곳에 붙인다")
    }

    // MARK: 지우기와 블록

    @Test("단어와 줄을 지운다")
    func deleting() throws {
        try bench.pick(.caret("s1/p11@0"))
        bench.window.perform("edit.delete.word")
        #expect(session.paragraphText == "세운다" || session.paragraphText == " 세운다", "\(session.paragraphText)")
        try bench.pick(.caret("s1/p12@4"))
        bench.window.perform("edit.delete.line-rest")
        #expect(session.paragraphText == "만들고 ")
        try bench.pick(.caret("s1/p13@2"))
        bench.window.perform("edit.delete.line")
        #expect(session.paragraphText == "")
    }

    @Test("F3을 이어 누르면 낱말, 문단, 문서로 넓어진다")
    func blocks() throws {
        try bench.pick(.caret("s1/p11@1"))
        var lengths: [Int] = []
        for _ in 0..<3 {
            bench.window.perform("edit.block")
            lengths.append(session.paragraphSelection.length)
        }
        #expect(lengths == [0, 3, 7], "계획을 → 계획을 세운다: \(lengths)")
        bench.window.perform("edit.block")
        #expect(session.place?.from.hasPrefix("s1/p1@") == true)
    }
}

@MainActor
private final class PasteboardFake: ClipboardBoard {
    private var items: [NSPasteboard.PasteboardType: String] = [:]
    init(_ content: ClipboardContent) { ClipboardBridge.write(content, to: self) }
    func clear() { items = [:] }
    func put(_ text: String, _ type: NSPasteboard.PasteboardType) { items[type] = text }
    func text(_ type: NSPasteboard.PasteboardType) -> String? { items[type] }
    var png: Data? { nil }
}

extension CGRect { fileprivate var center: CGPoint { CGPoint(x: midX, y: midY) } }
