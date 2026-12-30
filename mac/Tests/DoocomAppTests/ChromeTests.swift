import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 리본·속성 패널·눈금자·상태줄이 진짜 문서의 상태를 보여 주고, 누르면 문서가 바뀌는가
@MainActor
struct ChromeTests {
    @Test("리본의 모든 탭은 어느 폭에서도 잘리거나 겹치지 않는다", arguments: [CGFloat(720), 1000, 1240, 1600])
    func ribbonFits(width: CGFloat) throws {
        let bench = try Bench.report(.object(Report.picture))
        let ribbon = RibbonView(host: bench.window)
        for index in RibbonLayout.tabs.indices {
            ribbon.select(index)
            ribbon.frame = CGRect(x: 0, y: 0, width: width, height: ribbon.intrinsicContentSize.height)
            let surface = Surface(Palette.chrome)
            surface.frame = ribbon.frame
            surface.addSubview(ribbon)
            surface.appearance = NSAppearance(named: .aqua)
            ribbon.layoutSubtreeIfNeeded()
            #expect(Screen.faults(in: ribbon).isEmpty, "\(RibbonLayout.tabs[index].title) \(width): \(Screen.faults(in: ribbon))")
            #expect((ribbon.subviews.map(\.frame.maxX).max() ?? 0) <= width, "\(RibbonLayout.tabs[index].title)이 창 밖으로 나갔다")
            if width == 1240 { try Screen.shoot(surface, "부품-리본-\(RibbonLayout.tabs[index].title)") }
        }
    }

    @Test("창 전체가 두 구성, 밝음과 어둠, 세 폭에서 잘리거나 겹치지 않는다", arguments: ChromeLayout.allCases, [CGFloat(1000), 1240, 1600])
    func windowFits(layout: ChromeLayout, width: CGFloat) throws {
        for (look, appearance) in Screen.appearances {
            let bench = try Bench.shown(ViewOptions(layout: layout, inspector: layout == .compact), size: CGSize(width: width, height: 760), appearance: appearance)
            #expect(Screen.faults(in: bench.window.workspace).isEmpty, "\(layout) \(width): \(Screen.faults(in: bench.window.workspace))")
            try Screen.shoot(bench.frame, "창-\(layout == .ribbon ? "리본" : "간결")-\(look)-\(Int(width))")
        }
    }

    @Test("좁으면 덜 중요한 판부터 접고, 넓어지면 돌아온다")
    func panelsFold() {
        var options = ViewOptions(layout: .ribbon, sidebar: true, inspector: true)
        #expect(PanelRule.visible(options, width: 1240) == Panels(sidebar: true, inspector: true))
        #expect(PanelRule.visible(options, width: 1000) == Panels(sidebar: true, inspector: false))
        #expect(PanelRule.visible(options, width: 700) == Panels(sidebar: false, inspector: false))
        options.layout = .compact
        #expect(PanelRule.visible(options, width: 1000) == Panels(sidebar: false, inspector: true), "간결 구성에서는 속성 패널이 서식의 전부다")
        options.favored = .sidebar
        #expect(PanelRule.visible(options, width: 1000) == Panels(sidebar: true, inspector: false), "마지막에 연 판이 남는다")
        // 가장 좁은 창에서도 방금 연 판은 열린다. 그러지 않으면 ⌘F를 눌러도 아무 일이 없다.
        #expect(PanelRule.visible(options, width: 640) == Panels(sidebar: true, inspector: false))
        options.favored = .inspector
        #expect(PanelRule.visible(options, width: 640) == Panels(sidebar: false, inspector: true))
        options.favored = nil
        #expect(PanelRule.visible(options, width: 640) == Panels(sidebar: false, inspector: false))
    }

    /// (폭, 사이드바를 열어 두었는가, 마지막에 연 오른쪽 판, 보이는 판)
    @Test("본문이 넉넉하면 속성과 두컴 AI를 나란히 보이고, 모자라면 마지막에 연 쪽을 남긴다", arguments: [
        // 본문 520 + 속성 264 + 두컴 AI 340과 선 둘
        (1126, false, .assist, Panels(sidebar: false, inspector: true, assist: true)), (1125, false, .assist, Panels(sidebar: false, assist: true)), (1125, false, .inspector, Panels(sidebar: false, inspector: true)),
        // 거기에 사이드바 220과 선 하나
        (1347, true, .assist, Panels(inspector: true, assist: true)), (1346, true, .assist, Panels(assist: true)), (1346, true, .inspector, Panels(inspector: true)),
        (1240, true, .assist, Panels(assist: true)), (640, true, .assist, Panels(sidebar: false, assist: true, floats: true)),
    ] as [(CGFloat, Bool, Panels.Part, Panels)])
    func sideBySide(_ width: CGFloat, _ sidebar: Bool, _ latest: Panels.Part, _ expected: Panels) {
        var options = ViewOptions(sidebar: sidebar, inspector: true)
        (options.assist, options.latest) = (true, latest)
        #expect(PanelRule.visible(options, width: width) == expected)
        // 마지막에 연 속성이 ⌘F로 연 사이드바에 밀려 들어가지 않으면, 두컴 AI가 겹쳐서라도 보인다. 오른쪽이 비지 않는다.
        options.favored = .sidebar
        #expect(!PanelRule.visible(options, width: width).right.isEmpty)
        options.favored = nil
        // 하나만 열었으면 다른 것은 나타나지 않는다.
        options.inspector = false
        #expect(PanelRule.visible(options, width: width).inspector == false && PanelRule.visible(options, width: width).assist)
    }

    @Test("⌘K 판, 찾기, 표, 개체, 섞인 값의 창")
    func otherFaces() throws {
        func shoot(_ name: String, inspector: Bool = false, _ prepare: (Bench) throws -> Void) throws {
            for (look, appearance) in Screen.appearances {
                let own = Bench(try Report.make(), view: ViewOptions(inspector: inspector))
                own.window.window?.appearance = NSAppearance(named: appearance)
                own.window.window?.title = "2026년 사업 추진 계획.hwpx"
                own.resize(CGSize(width: 1240, height: 760))
                try prepare(own)
                own.settle()
                #expect(Screen.faults(in: own.window.workspace).isEmpty, "\(name): \(Screen.faults(in: own.window.workspace))")
                try Screen.shoot(own.frame, "창-\(name)-\(look)")
            }
        }
        try shoot("기능 검색") { $0.window.workspace.openPalette(host: $0.window).search("ㅈㄱ") }
        try shoot("찾기") {
            $0.window.perform("edit.find")
            $0.window.workspace.sidebar.find.start(with: "문서")
            $0.window.workspace.sidebar.find.step(1)
            $0.window.workspace.sidebar.find.search()
            #expect($0.window.workspace.sidebar.find.descendants(NSTextField.self).contains { $0.stringValue == "1 / 4곳" }, "찾은 것이 그대로면 다시 읽어도 자리를 지킨다")
        }
        try shoot("표", inspector: true) {
            $0.window.workspace.sidebar.select(.pages)
            $0.window.workspace.ribbon.select(titled: "표")
            $0.window.workspace.inspector.select(3)
            try $0.pick(.cells("r2c2:r3c3"))
        }
        try shoot("개체", inspector: true) {
            $0.window.workspace.inspector.select(3)
            try $0.pick(.object(Report.box))
            $0.window.workspace.ribbon.select(titled: "그림·도형")
        }
        try shoot("섞인 값", inspector: true) {
            $0.window.workspace.inspector.select(1)
            try $0.pick(.span("s1/p1@0", "s1/p3@5"))
        }
    }

    @Test("가장 작은 창에서도 ⌘F가 찾기 칸을 열고, ⌘K의 판이 창 안에 있다")
    func smallest() throws {
        let bench = try Bench.shown(size: CGSize(width: 640, height: 420))
        bench.window.perform("edit.find")
        bench.window.refreshNow()
        bench.window.workspace.layoutSubtreeIfNeeded()
        #expect(bench.window.state.panels.sidebar && !bench.window.workspace.sidebar.isHidden && bench.window.workspace.sidebar.pane == .find)
        let palette = bench.window.workspace.openPalette(host: bench.window)
        #expect(bench.window.workspace.bounds.contains(palette.frame), "\(palette.frame)")
        try Screen.shoot(bench.window.workspace, "가장 작은 창-⌘K")
        bench.window.workspace.closePalette()
    }

    @Test("색 창의 색은 그 칸의 문서를 쓰고 있을 때만 받는다")
    func colorPanel() {
        var (chosen, isOurs): ([String], Bool) = ([], true)
        let grid = ColorGrid(selected: nil, allowsNone: false, isOurs: { isOurs }) { chosen.append($0) }
        grid.take(NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1))
        isOurs = false
        grid.take(NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1))
        #expect(chosen == ["#ff0000"])
    }

    @Test("그림 단추의 묶음은 화살표로 옮겨 고른다")
    func iconArrows() throws {
        var chosen: [String] = []
        let picker = IconPicker("방향", [.init("a", "가", .symbol("bold")), .init("b", "나", .symbol("italic")), .init("c", "다", .symbol("underline"))]) { chosen.append($0) }
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 200, height: 60), styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView?.addSubview(picker)
        let buttons = picker.descendants(ToolButton.self)
        #expect(window.makeFirstResponder(buttons[0]))
        for code in [0x7C, 0x7C, 0x7C, 0x7B] as [UInt16] {
            let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.numericPad, .function], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: code))
            window.firstResponder?.keyDown(with: event)
        }
        #expect(chosen == ["b", "c", "b"] && window.firstResponder === buttons[1])
    }

    @Test("단추와 칸이 문서를 바꾸고, 값은 단위를 읽는다")
    func controls() throws {
        let bench = try Bench.report()
        let controls = ControlSet(host: bench.window)
        let bold = controls.button("char.bold")
        #expect(bold.state == .off)
        bold.press()
        #expect(bench.value("char.format", "set.bold") == true)
        controls.update(bench.window.state)
        let size = try #require(controls.field(.size) as? NumberField)
        #expect(size.value == 10)
        func enter(_ text: String) {
            size.input.stringValue = text
            size.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
        }
        enter("5mm")
        // 5mm = 14.17pt
        #expect(bench.value("char.format", "set.size") == "14.17pt")
        enter("엉뚱한 말")
        #expect(bench.value("char.format", "set.size") == "14.17pt", "읽을 수 없는 값은 보내지 않는다")
        (controls.field(.font) as? FontField)?.choose("맑은 고딕")
        #expect(bench.value("char.format", "set.font.latin") == "맑은 고딕")
        (controls.field(.highlight) as? ColorField)?.choose("#ffee00")
        #expect(bench.value("char.format", "set.shade") == "#FFEE00")
        let spacing = try #require(controls.field(.lineSpacing) as? NumberField)
        #expect(spacing.value == 160)
        spacing.input.stringValue = "200"
        spacing.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
        #expect(bench.value("para.format", "set.line_spacing") == ["percent": 200])
    }

    @Test("자간·장평·크기를 바꾸면 상태줄이 지금 값을 말하고, 섞였으면 그렇다고 한다")
    func toldValues() throws {
        let bench = try Bench.report()
        func told(_ id: CommandID) -> String? {
            bench.window.perform(id)
            return bench.window.workspace.status.message?.text
        }
        #expect(told("char.spacing.narrower") == "자간 -1%" && told("char.spacing.narrower") == "자간 -2%")
        #expect(told("char.ratio.narrower") == "장평 99%" && told("char.larger") == "글자 크기 11 pt")
        // 제목(20pt)과 본문에 걸치면 저마다 커진다.
        try bench.pick(.span("s1/p1@0", "s1/p3@2"))
        #expect(told("char.larger") == "글자 크기: 글자마다 다릅니다")
        // 고른 글이 없어도 이어 칠 글의 값을 말한다.
        try bench.pick(.caret("s1/p5@3"))
        #expect(told("char.spacing.wider") == "자간 1%")
        // 말할 것이 없는 기능은 앞의 말을 지운다.
        try bench.pick(.text(Report.body, 0, 5))
        #expect(told("char.bold") == nil)
    }

    @Test("블록 합계는 셀 블록에서만 되고, 빈칸에 적고 말한다")
    func sums() throws {
        let bench = try Bench.report()
        for (at, text) in [("r2c2", "1,200"), ("r3c2", "300")] {
            try bench.session.run([EngineOperation("cell.clear", ["table": .string(Report.table), "cells": .string(at)]), EngineOperation("text.insert", ["at": .string("\(Report.table)/\(at)/p1"), "text": .string(text)])])
        }
        try bench.session.run([EngineOperation("table.insert_rows", ["table": .string(Report.table), "row": 3])])
        bench.page.refresh(contentChanged: true)
        try bench.pick(.caret("\(Report.table)/r2c2/p1"))
        #expect(CommandTable["table.sum"].unavailable(in: bench.window.state) != nil)
        try bench.pick(.cells("r2c2:r4c2"))
        bench.window.perform("table.sum")
        #expect(bench.window.workspace.status.message?.text == "2칸을 더했습니다: 1,500")
        #expect(bench.session.paragraphs.contains { $0.at == "\(Report.table)/r4c2/p1" && $0.text == "1,500" })
        try bench.pick(.cells("r2c2:r3c2"))
        bench.window.perform("table.average")
        #expect(bench.window.workspace.status.message?.text == "2칸의 평균을 냈습니다: 750. 끝에 빈칸을 함께 선택하지 않아 표에는 적지 않았습니다")
        #expect(bench.session.context?.selected.cells == "r2c2:r3c2", "적지 않았으면 고른 것도 그대로다")
    }

    @Test("한 줄 당기기는 줄 수와 자간을 말하고, 안 되면 까닭을 말한다")
    func tighten() throws {
        let bench = try Bench.report(.caret("s1/p2@1"))
        bench.window.perform("para.tighten")
        #expect(bench.window.workspace.status.message?.text == "한 줄짜리 문단이라 당길 줄이 없습니다")
        // 둘째 줄에 한두 글자만 남게 글을 맞춘다.
        let length = { bench.session.paragraphs.first { $0.at == "s1/p5" }?.text.utf16.count ?? 0 }
        let lines = { Set(bench.session.areas(from: "s1/p5@0", to: "s1/p5@\(length())").map(\.rect.minY)).count }
        let first = lines()
        for _ in 0..<80 where lines() == first { try bench.session.run([EngineOperation("text.insert", ["at": "s1/p5", "text": "가"])]) }
        let before = lines()
        bench.page.refresh(contentChanged: true)
        try bench.pick(.caret("s1/p5@3"))
        bench.window.perform("para.tighten")
        #expect(bench.window.workspace.status.message?.text.hasSuffix("줄여 한 줄을 줄였습니다") == true, "\(String(describing: bench.window.workspace.status.message?.text))")
        #expect(lines() == before - 1 && bench.session.state?.undoName == "한 줄 당기기")
    }

    /// 바로 하는 기능마다: 고르는 곳, 바뀌어야 하는 값
    @Test("바로 하는 서식 단추가 저마다의 값을 바꾸고 한 번에 되돌려진다", arguments: [
        ("char.italic", "char.format|set.italic", "true"), ("char.underline", "char.format|set.underline.kind", "solid"), ("char.strike", "char.format|set.strike.kind", "solid"), ("char.outline", "char.format|set.outline", "solid"),
        ("char.superscript", "char.format|set.script", "superscript"), ("char.subscript", "char.format|set.script", "subscript"), ("char.larger", "char.format|set.size", "11pt"), ("char.smaller", "char.format|set.size", "9pt"),
        ("char.spacing.wider", "char.format|set.spacing.hangul", "1"), ("char.spacing.narrower", "char.format|set.spacing.latin", "-1"), ("char.ratio.wider", "char.format|set.ratio.hangul", "101"), ("char.ratio.narrower", "char.format|set.ratio.hangul", "99"),
        ("char.color.red", "char.format|set.color", "#FF0000"), ("para.align.right", "para.format|set.alignment", "right"), ("para.align.distribute", "para.format|set.alignment", "distribute"), ("para.spacing.wider", "para.format|set.line_spacing.percent", "170"),
        ("para.indent", "para.format|set.margin_left", "10pt"), ("para.right.wider", "para.format|set.margin_right", "10pt"), ("para.first.indent", "para.format|set.indent", "10pt"), ("para.first.outdent", "para.format|set.indent", "-10pt"),
        ("style.apply.2", "style.apply|style", "본문"),
    ])
    func directCommands(id: String, path: String, expected: String) throws {
        let bench = try Bench.report()
        let parts = path.split(separator: "|").map(String.init)
        func now() -> String? {
            switch bench.value(parts[0], parts[1]) {
            case .bool(let own)?: "\(own)"
            case .number(let own)?: "\(Int(own))"
            case .string(let own)?: own
            default: nil
            }
        }
        let before = now()
        bench.window.perform(CommandID(id))
        #expect(now() == expected && before != expected)
        #expect(bench.session.undo())
        #expect(now() == before)
    }

    @Test("목록 단추는 켜고 끄고 바꾼다")
    func lists() throws {
        let bench = try Bench.report()
        for (id, kind) in [("para.list.bullet", "bullet"), ("para.list.number", "number"), ("para.list.outline", "outline"), ("para.list.outline", "none")] {
            bench.window.perform(CommandID(id))
            bench.window.refreshNow()
            #expect(bench.session.formats?.list == kind)
        }
        try bench.pick(.caret("s1/p12@0"))
        bench.window.perform("para.level.down")
        #expect(bench.value("list.number", "level") == 2)
        bench.window.perform("para.level.up")
        #expect(bench.value("list.number", "level") == 1)
    }

    @Test("켜짐과 섞임이 화면을 읽어 주는 사람에게도 전해진다")
    func buttonStates() throws {
        let bench = try Bench.report(.text(Report.title, 0, 3))
        let controls = ControlSet(host: bench.window)
        let bold = controls.button("char.bold")
        #expect(bold.state == .on && bold.accessibilityValue() as? String == "켬" && bold.accessibilityLabel() == "진하게")
        try bench.pick(.span("s1/p1@0", "s1/p3@5"))
        controls.update(bench.window.state)
        #expect(bold.state == .mixed && bold.accessibilityValue() as? String == "혼합")
        let merge = controls.button("cell.merge")
        #expect(!merge.isEnabled && merge.accessibilityHelp() == "셀 블록을 설정하면 사용할 수 있습니다(F5)")
    }

    @Test("눈금자에서 끈 자리가 문서의 여백과 들여쓰기와 탭이 된다")
    func ruler() throws {
        let bench = try Bench.report()
        try bench.session.run([EngineOperation("para.format", ["from": "s1/p3", "to": "s1/p3", "set": ["indent": "10pt", "tabs": ["stops": [["position": "100pt"]]]]])])
        bench.resize(CGSize(width: 1240, height: 760))
        let ruler = bench.window.workspace.ruler
        ruler.follow(pageLeft: 100, zoom: 1)
        func drag(_ from: CGFloat, _ y: CGFloat, to: CGFloat, _ modifiers: NSEvent.ModifierFlags = []) throws {
            func event(_ type: NSEvent.EventType, _ x: CGFloat) throws -> NSEvent {
                try #require(NSEvent.mouseEvent(with: type, location: ruler.convert(CGPoint(x: x, y: y), to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            }
            // 앞의 끌기로 문서가 바뀌면 눈금자는 본문을 따라 제자리로 간다.
            bench.window.refreshNow()
            ruler.follow(pageLeft: 100, zoom: 1)
            ruler.mouseDown(with: try event(.leftMouseDown, from))
            ruler.mouseDragged(with: try event(.leftMouseDragged, to))
            ruler.mouseUp(with: try event(.leftMouseUp, to))
        }
        // 왼쪽 여백 30mm = 85.04pt. 첫 줄을 본문 왼쪽에서 20mm(56.69pt) 떨어진 곳으로
        try drag(195.04, 4, to: 100 + 85.04 + 56.9)
        #expect(bench.value("para.format", "set.indent") == "56.69pt")
        // 나머지 줄을 10mm로. 첫 줄은 제자리에 남는다: 56.69 - 28.35 = 28.34
        try drag(185.04, 18, to: 185.04 + 28.2)
        #expect(bench.value("para.format", "set.margin_left") == "28.35pt" && bench.value("para.format", "set.indent") == "28.34pt")
        // 탭은 문단의 여백과 상관없이 본문의 왼쪽 끝에서 잰다.
        try drag(185.04 + 100, 18, to: 185.04 + 56.69)
        let tab = try #require(bench.value("para.format", "set.tabs.stops")?.array?.first?["position"]?.length(in: .point))
        #expect(abs(tab - 56.69) < 1.5, "1mm씩 붙는다: \(tab)")
        // 용지의 왼쪽 여백을 20mm로
        try drag(185.04, 10, to: 100 + 56.6)
        #expect(bench.value("page.setup", "set.left") == "56.69pt")
    }

    @Test("눈금자를 누르면 탭이 생기고 끌어내리면 없어지며, 끄는 동안 본문에 자리와 값이 보인다. 문단마다 탭이 다르면 지우지 않는다")
    func rulerTabs() throws {
        let bench = try Bench.report(.caret("s1/p3@0"))
        bench.resize(CGSize(width: 1240, height: 760))
        let ruler = bench.window.workspace.ruler
        func send(_ type: NSEvent.EventType, _ x: CGFloat, _ y: CGFloat = 15) throws {
            let own = try #require(NSEvent.mouseEvent(with: type, location: ruler.convert(CGPoint(x: x, y: y), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            switch type { case .leftMouseDown: ruler.mouseDown(with: own); case .leftMouseDragged: ruler.mouseDragged(with: own); default: ruler.mouseUp(with: own) }
        }
        func ready() { bench.window.refreshNow(); ruler.follow(pageLeft: 100, zoom: 1) }
        func tabs() -> [Double] { bench.value("para.format", "set.tabs.stops")?.array?.compactMap { $0["position"]?.length(in: .millimeter) } ?? [] }
        let left = 100 + 85.04
        ready()
        // 본문 왼쪽에서 40mm를 누른다.
        try send(.leftMouseDown, left + 113.4)
        #expect(bench.page.ruling?.reading == "탭 40 mm")
        try send(.leftMouseUp, left + 113.4)
        #expect(tabs().count == 1 && abs(tabs()[0] - 40) < 0.05 && bench.page.ruling == nil)
        ready()
        try send(.leftMouseDown, left + 200)
        try send(.leftMouseDragged, left + 226.8)
        try send(.leftMouseUp, left + 226.8)
        #expect(tabs().map { $0.rounded() } == [40, 80])
        ready()
        try send(.leftMouseDown, left + 113.4)
        try send(.leftMouseDragged, left + 113.4, 60)
        #expect(bench.page.ruling?.reading == "놓으면 탭이 제거됩니다")
        try send(.leftMouseUp, left + 113.4, 60)
        #expect(tabs().map { $0.rounded() } == [80])
        for _ in 0..<3 { #expect(bench.session.undo()) }
        #expect(tabs().isEmpty, "한 번에 하나씩 되돌려진다")
        // 문단마다 탭이 다르다.
        try bench.session.run([EngineOperation("para.format", ["from": "s1/p3", "to": "s1/p3", "set": ["tabs": ["stops": [["position": "10mm"], ["position": "30mm"]]]]])])
        try bench.pick(.span("s1/p3@0", "s1/p5@1"))
        ready()
        let recorded = bench.session.recorded
        try send(.leftMouseDown, left + 113.4)
        try send(.leftMouseUp, left + 113.4)
        #expect(bench.session.recorded == recorded && bench.window.workspace.status.message?.text.contains("눈금자로 추가할 수 없습니다") == true)
    }

    @Test("탭은 글자가 실제로 서는 곳에 생긴다. 여백이 있는 문단에서도 표의 칸에서도 같다")
    func rulerMeasuresFromTheColumn() throws {
        let bench = try Bench.report()
        try bench.session.run([EngineOperation("para.format", ["from": "s1/p3", "to": "s1/p3", "set": ["margin_left": "30pt"]])])
        bench.resize(CGSize(width: 1240, height: 760))
        let ruler = bench.window.workspace.ruler
        func press(_ x: CGFloat, _ y: CGFloat = 15, to: CGFloat? = nil, escape: Bool = false) throws {
            func own(_ type: NSEvent.EventType, _ x: CGFloat) throws -> NSEvent { try #require(NSEvent.mouseEvent(with: type, location: ruler.convert(CGPoint(x: x, y: y), to: nil), modifierFlags: .option, timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)) }
            bench.window.refreshNow()
            ruler.follow(pageLeft: 0, zoom: 1)
            ruler.mouseDown(with: try own(.leftMouseDown, x))
            if let to { ruler.mouseDragged(with: try own(.leftMouseDragged, to)) }
            if escape { #expect(bench.page.cancelDrag() && bench.page.ruling == nil) }
            ruler.mouseUp(with: try own(.leftMouseUp, to ?? x))
        }
        // 첫 글자 앞에 탭을 넣으면 글은 누른 자리에 선다.
        for (paragraph, x) in [("s1/p3", CGFloat(200)), ("\(Report.table)/r2c1/p1", 150)] {
            try bench.session.run([EngineOperation("text.insert", ["at": .string("\(paragraph)@0"), "text": "\t"])])
            try bench.session.select(from: "\(paragraph)@1", to: "\(paragraph)@1")
            bench.page.refresh(contentChanged: true)
            try press(x)
            #expect(abs(bench.session.caret.rect.minX - x) < 0.2, "\(paragraph): \(bench.session.caret.rect.minX)")
        }
        // 탭의 바로 위쪽 반을 눌러도 하나 더 생기지 않고, Esc를 누르면 끌기가 버려진다. 왼쪽 끝 너머로 끌어도 음수가 되지 않는다.
        func tabs() -> [Double] { bench.value("para.format", "set.tabs.stops")?.array?.compactMap { $0["position"]?.length(in: .point) } ?? [] }
        let before = tabs()
        #expect(before.count == 1)
        try press(150, 3)
        #expect(tabs() == before)
        try press(150, to: 170, escape: true)
        #expect(tabs() == before)
        try press(150, to: 1)
        #expect(tabs().count == 1 && tabs()[0] > 0)
    }

    @Test("맞쪽 편집의 짝수 쪽에서는 눈금자의 왼쪽 손잡이가 오른쪽 여백이고, 본문의 첫 글자는 여백이 아니다")
    func mirroredPage() throws {
        let bench = try Bench.report()
        // 배치하지 않은 눈금자는 높이가 0이라 어디를 눌러도 아래쪽 손잡이가 잡힌다.
        bench.resize(CGSize(width: 1240, height: 760))
        try bench.session.run([
            EngineOperation("page.setup", ["at": "s1/p1", "set": ["binding": "facing", "left": "40mm", "right": "15mm", "gutter": "5mm"]]),
            EngineOperation("page.break", ["at": "s1/p3"]),
        ])
        bench.page.refresh(contentChanged: true)
        try bench.session.select(from: "s1/p3@0", to: "s1/p3@0")
        bench.window.refreshNow()
        let paper = try #require(bench.window.state.paper)
        #expect(bench.session.caret.page == 1 && paper.mirrored && abs(paper.body.x - 42.52) < 0.05, "\(paper)")
        let first = bench.session.caret.rect
        #expect(abs(first.minX - paper.body.x) < 0.1)
        let at = bench.page.viewRect(PagePlace(page: 1, rect: CGRect(x: first.minX + 20, y: first.midY, width: 0, height: 0))).origin
        #expect(Press.at(at, in: bench.page).press == .content)
        let ruler = bench.window.workspace.ruler
        ruler.follow(pageLeft: 0, zoom: 1)
        func own(_ type: NSEvent.EventType, _ x: CGFloat) throws -> NSEvent { try #require(NSEvent.mouseEvent(with: type, location: ruler.convert(CGPoint(x: x, y: 10), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)) }
        // 오른쪽 손잡이가 왼쪽 여백이다. 오른쪽 끝에서 50mm로 끌면 제본 여백 5mm를 뺀 45mm다.
        let handle = CGFloat(paper.body.x + paper.body.width)
        try ruler.mouseDown(with: own(.leftMouseDown, handle))
        try ruler.mouseDragged(with: own(.leftMouseDragged, CGFloat(paper.width) - 141.73))
        #expect(bench.page.ruling?.reading == "용지 왼쪽 45 mm")
        try ruler.mouseUp(with: own(.leftMouseUp, CGFloat(paper.width) - 141.73))
        #expect(bench.value("page.setup", "set.left")?.length(in: .millimeter).map { ($0 * 10).rounded() } == 450)
        #expect(bench.value("page.setup", "set.right")?.length(in: .millimeter).map { ($0 * 10).rounded() } == 150)
    }

    @Test("좌우 여백이 같은 맞쪽 편집에서도 짝수 쪽의 손잡이는 끈 쪽의 여백을 고친다")
    func mirroredWithEqualMargins() throws {
        let bench = try Bench.report()
        bench.resize(CGSize(width: 1240, height: 760))
        try bench.session.run([EngineOperation("page.setup", ["at": "s1/p1", "set": ["binding": "facing", "left": "30mm", "right": "30mm"]]), EngineOperation("page.break", ["at": "s1/p3"])])
        try bench.session.select(from: "s1/p3@0", to: "s1/p3@0")
        bench.page.refresh(contentChanged: true)
        bench.window.refreshNow()
        let ruler = bench.window.workspace.ruler
        ruler.follow(pageLeft: 0, zoom: 1)
        func own(_ type: NSEvent.EventType, _ x: CGFloat) throws -> NSEvent { try #require(NSEvent.mouseEvent(with: type, location: ruler.convert(CGPoint(x: x, y: 10), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)) }
        let before = try #require(bench.window.state.paper)
        let edge = CGFloat(before.body.x + before.body.width)
        try ruler.mouseDown(with: own(.leftMouseDown, edge))
        try ruler.mouseDragged(with: own(.leftMouseDragged, edge - 28.35))
        try ruler.mouseUp(with: own(.leftMouseUp, edge - 28.35))
        let after = try #require(bench.session.paper(ofPage: 1))
        #expect(abs(after.body.x - before.body.x) < 0.1 && abs(before.body.width - after.body.width - 28.35) < 0.5, "\(after.body)")
    }

    @Test("조판 부호와 투명 선은 켠 창의 본문에만 보이고, 내보내기와 쪽 목록과 다음 창에는 없다")
    func marks() throws {
        let preferences = Preferences(store: nil)
        preferences.zoom = 1
        func window() throws -> DocumentWindowController {
            let own = DocumentWindowController(session: try Report.make(), preferences: preferences)
            own.window?.setContentSize(CGSize(width: 1240, height: 800))
            own.workspace.layoutSubtreeIfNeeded()
            return own
        }
        let own = try window()
        try own.session.run([EngineOperation("cell.border", ["table": .string(Report.table), "edges": ["all"], "line": "none"])])
        own.pageView.refresh(contentChanged: true)
        func picture() throws -> Data { try #require(Screen.shoot(own.pageView, "본문").tiffRepresentation) }
        func exported() throws -> [UInt8] {
            let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
            let context = try #require(CGContext(data: nil, width: 595, height: 842, bitsPerComponent: 8, bytesPerRow: 595 * 4, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
            own.session.draw(page: 0, in: context)
            return Array(UnsafeRawBufferPointer(start: context.data, count: 595 * 4 * 842))
        }
        let (before, plain) = (try picture(), try exported())
        for id in ["view.marks", "view.bare-lines"] as [CommandID] {
            own.perform(id)
            own.refreshNow()
            #expect(CommandTable[id].check?(own.state) == .on)
            #expect(try picture() != before && exported() == plain)
            #expect(try !window().options.marks && !window().options.bareLines)
            own.perform(id)
            #expect(try picture() == before)
        }
    }

    @Test("보기 메뉴의 개요와 쪽은 그 장을 열고 목록에 초점을 두며, 화살표를 움직이면 본문이 따라온다. 개요가 없으면 쪽이다")
    func sidebarFromMenu() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        bench.window.setOptions(ViewOptions(sidebar: false))
        bench.resize(CGSize(width: 1240, height: 760))
        bench.window.perform("view.outline")
        let sidebar = bench.window.workspace.sidebar
        let list = try #require(bench.window.window?.firstResponder as? NSTableView)
        #expect(bench.window.options.sidebar && sidebar.pane == .outline && CommandTable["view.outline"].check?(bench.window.state) == .on)
        let before = try #require(bench.session.place?.to)
        list.selectRowIndexes([1], byExtendingSelection: false)
        #expect(bench.session.place?.to != before && bench.window.window?.firstResponder === list, "초점은 목록에 남는다")
        // 커서를 옮겨 목록이 따라온 것은 본문을 다시 옮기지 않는다.
        try bench.pick(.caret("s1/p5@3"))
        #expect(bench.session.place?.to == "s1/p5@3")
        bench.window.perform("view.pages")
        #expect(sidebar.pane == .pages && CommandTable["view.pages"].check?(bench.window.state) == .on)
        let plain = Bench(try EngineSession(newDocument: "hwpx"))
        plain.resize(CGSize(width: 1240, height: 760))
        plain.window.perform("view.outline")
        #expect(plain.window.workspace.sidebar.pane == .pages)
    }

    @Test("상태줄의 쪽을 누르면 찾아가기, 글자 수를 누르면 문서 정보다. 벗어나서 놓으면 그만둔다")
    func statusBarPresses() throws {
        let bench = try Bench.report(.caret(Report.body))
        bench.resize(CGSize(width: 1240, height: 760))
        let status = bench.window.workspace.status
        func press(_ x: CGFloat, release: CGFloat? = nil) throws {
            for (type, at) in [(NSEvent.EventType.leftMouseDown, x), (.leftMouseUp, release ?? x)] {
                let event = try #require(NSEvent.mouseEvent(with: type, location: status.convert(CGPoint(x: at, y: 13), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
                if type == .leftMouseDown { status.mouseDown(with: event) } else { status.mouseUp(with: event) }
            }
        }
        try press(20, release: 700)
        #expect(bench.window.dialog == nil)
        try press(20)
        #expect(bench.window.dialog?.view.spec.title == CommandTable["edit.go-to"].name)
        bench.window.dialog?.close()
        let parts = try #require(status.accessibilityChildren()).compactMap { $0 as? NSAccessibilityElement }
        #expect(parts.compactMap { $0.accessibilityLabel() } == ["\(status.text(.page)), 다른 쪽으로 가기", "\(status.text(.characters)), 문서 정보와 통계 보기"])
        #expect(parts[1].accessibilityPerformPress() && bench.window.dialog?.view.spec.title == "문서 정보")
        bench.window.dialog?.close()
    }

    @Test("앱과 윈도우 메뉴는 시스템의 말이고 서비스가 제자리에 있다. 서비스에 고른 글을 주고 돌려받은 글로 바꾼다")
    func systemMenus() throws {
        let bar = MainMenu.make(appName: Brand.current.name, keymap: Keymap())
        let titles = { (index: Int) in bar.items[index].submenu?.items.map { $0.isSeparatorItem ? "-" : $0.title } ?? [] }
        let name = Brand.current.name
        #expect(titles(0) == ["\(name)에 관하여", "업데이트 확인…", "-", "설정…", "-", "서비스", "-", "\(name) 가리기", "기타 가리기", "모두 보기", "-", "\(name) 종료"])
        #expect(bar.items.first { $0.title == "윈도우" }?.submenu?.items.contains { $0.title == "모두 앞으로 가져오기" } == true)
        let bench = try Bench.report(.text(Report.body, 0, 2))
        #expect(bench.page.validRequestor(forSendType: .string, returnType: .string) as? PageView === bench.page)
        let board = NSPasteboard.withUniqueName()
        #expect(bench.page.writeSelection(to: board, types: [.string]) && board.string(forType: .string) == "우리")
        board.clearContents()
        board.setString("너희", forType: .string)
        #expect(bench.page.readSelection(from: board) && bench.session.paragraphs.contains { $0.text.contains("너희 기관") })
        #expect(bench.session.undo())
        try bench.pick(.caret("s1/p3@0"))
        // AppKit은 이 이름으로만 부른다.
        for name in ["writeSelectionToPasteboard:types:", "readSelectionFromPasteboard:"] { #expect(bench.page.responds(to: NSSelectorFromString(name)), "\(name)") }
        #expect(!(bench.page.validRequestor(forSendType: .string, returnType: nil) is PageView))
    }

    @Test("개요와 쪽 목록은 문서의 것을 보이고 누르면 그리로 간다")
    func sidebar() throws {
        let bench = try Bench.report()
        bench.resize(CGSize(width: 1240, height: 760))
        let outline = bench.window.outline
        #expect(outline.map(\.text) == ["사업 개요", "추진 배경", "세부 추진 계획", "기대 효과"] && outline.map(\.level) == [1, 2, 1, 1])
        #expect(outline.first?.label == "1.")
        let list = try #require(bench.window.workspace.sidebar.descendant(OutlinePane.self))
        // 커서가 든 절의 제목이 칠해진다. 모두 한 쪽에 있어도 그렇다.
        for (at, row) in [("s1/p1@3", -1), ("s1/p3@4", 0), ("s1/p5@0", 1), ("\(Report.table)/r2c1/p1@0", 2), ("s1/p12@0", 3)] {
            try bench.pick(.caret(at))
            #expect(list.table.selectedRow == row, "\(at)")
        }
        bench.window.go(to: outline[2].at, outline[2].at)
        #expect(bench.session.paragraphText == "세부 추진 계획")
        bench.window.workspace.sidebar.select(.pages)
        bench.settle()
        #expect(bench.window.workspace.sidebar.descendants(PageThumbnail.self).count == min(bench.session.pageCount, 4) || bench.session.pageCount > 4)
        bench.window.perform("para.list.outline")
        #expect(bench.window.outline.count == 3, "개요를 풀면 목록에서도 빠진다")
    }
}
