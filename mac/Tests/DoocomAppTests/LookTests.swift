import AppKit
@testable import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 사람이 화면을 보고 바로 알아챈 것들. 보이는 그림과 글로 본다.
@MainActor
struct LookTests {
    private func open(_ id: DialogID, in bench: Bench, tab: Int = 0) throws -> (DialogController, Hand) {
        bench.window.present(id)
        let dialog = try #require(bench.window.dialog)
        dialog.view.select(tab)
        return (dialog, Hand(view: dialog.view))
    }

    private func texts(_ view: NSView) -> [String] { view.descendants(NSTextField.self).filter { !$0.isHiddenOrHasHiddenAncestor }.map(\.stringValue) }

    /// 두 그림에서 뚜렷이 다른 점의 비율
    private func difference(_ a: NSBitmapImageRep, _ b: NSBitmapImageRep) -> Double {
        guard a.pixelsWide == b.pixelsWide, a.pixelsHigh == b.pixelsHigh, let one = a.bitmapData, let two = b.bitmapData else { return 1 }
        let count = a.bytesPerRow * a.pixelsHigh
        return Double((0..<count).filter { abs(Int(one[$0]) - Int(two[$0])) > 96 }.count) / Double(count)
    }

    // MARK: 문서의 상태

    @Test("고칠 수 없는 문서에서는 고치는 도구가 꺼지고 까닭을 말하며, 보는 도구는 켜져 있다")
    func readOnly() {
        var state = DocumentState()
        (state.engineCommands, state.engine.editable) = (Set(EngineName.allCases), false)
        for id in ["char.bold", "table.create", "insert.picture", "edit.replace", "edit.paste", "edit.delete.line", "file.password", "page.break.page"] as [CommandID] {
            #expect(CommandTable[id].unavailable(in: state) == "배포용 문서는 읽기만 할 수 있습니다", "\(id)")
        }
        for id in ["edit.find", "edit.go-to", "view.zoom.in", "file.information"] as [CommandID] { #expect(CommandTable[id].unavailable(in: state) == nil, "\(id)") }
        let host = SilentHost(state)
        let controls = ControlSet(host: host)
        for field in [FormatField.font, .size, .color, .ratio] {
            let own = controls.field(field)
            #expect((own as? NSControl)?.isEnabled == false || (own as? FieldBox)?.isEnabled == false, "\(field)")
        }
        #expect(!controls.menuButton("edit.paste", ["edit.paste", "edit.paste.text"]).isEnabled && controls.menuButton("edit.find", ["edit.find", "edit.replace"]).isEnabled, "펼칠 것이 모두 꺼졌을 때만 끈다")
        #expect(StyleGallery(count: 4, controls: controls, host: host).alphaValue < 0.6)
    }

    // MARK: 미리보기

    @Test("미리보기는 이 Mac에 없는 글꼴도 본문과 같은 글꼴로 그린다", arguments: [DialogID.charShape, .styles])
    func previewFonts(id: DialogID) throws {
        // 없는 명조와 없는 고딕은 본문에서 AppleMyungjo와 Apple SD Gothic Neo로 갈린다.
        let pictures = try ["없는 명조", "없는 고딕"].map { font in
            let bench = try Bench.report()
            bench.window.run(EngineCall(.charFormat, with: ["set": ["font": .string(font), "size": "24pt"]]))
            bench.window.run(EngineCall(.styleCreate) { ["name": "새 모양", "like": .string($0.place.from)] })
            bench.window.run(EngineCall(.styleApply, with: ["style": "새 모양"]))
            let (dialog, _) = try open(id, in: bench)
            let preview = try #require(dialog.view.descendants(NSView.self).first { $0.accessibilityLabel()?.hasSuffix("미리보기") == true })
            // 글꼴의 이름을 적은 아래쪽은 보지 않는다.
            let image = try Screen.shoot(preview, "미리보기-\(id.rawValue)-\(font)")
            dialog.close()
            return image
        }
        let top = pictures.map { image -> [UInt8] in Array(UnsafeBufferPointer(start: image.bitmapData!, count: image.bytesPerRow * image.pixelsHigh * 6 / 10)) }
        let changed = zip(top[0], top[1]).filter { abs(Int($0) - Int($1)) > 96 }.count
        #expect(changed > 400, "명조와 고딕이 같게 보인다: \(changed)")
    }

    // MARK: 그림과 이름

    @Test("그림만 보고 헷갈리면 안 되는 단추들은 그림이 서로 다르다", arguments: [
        ["object.front", "object.forward", "object.backward", "object.back", "object.over-text", "object.behind-text"], ["char.shape", "style.dialog"],
        // 폭이 좁으면 이름 없이 그림만 남는다.
        ["table.to-text", "table.from-text", "para.align.left"],
    ] as [[CommandID]])
    func distinctIcons(ids: [CommandID]) throws {
        let pictures = try ids.map { id in
            let view = NSImageView(image: try #require(CommandTable[id].icon).image(points: 26))
            view.frame = CGRect(x: 0, y: 0, width: 40, height: 40)
            view.appearance = NSAppearance(named: .aqua)
            return try Screen.shoot(view, "그림-\(id.name)")
        }
        // 같은 그림이면 0이다. 화면이 없는 CI에서는 심벌이 흐려져 이 Mac에서 0.020인 것이 0.008까지 준다(macos-26 실행기에서 잼).
        for one in ids.indices { for other in ids.indices where other > one { #expect(difference(pictures[one], pictures[other]) > 0.004, "\(ids[one])와 \(ids[other])의 그림이 같아 보인다") } }
    }

    @Test("무엇을 할지 고르는 그림 단추에는 이름이 보인다")
    func namedChoices() throws {
        let bench = try Bench.report(.cells("r2c1:r3c2"))
        for (id, tab, names) in [(DialogID.deleteLines, 0, ["선택한 줄", "선택한 칸"]), (.insertLines, 0, ["위에 줄", "오른쪽에 칸"]), (.table, 2, ["어울림", "자리 차지", "글 앞으로", "글 뒤로"])] {
            let (dialog, _) = try open(id, in: bench, tab: tab)
            let buttons = dialog.view.form.descendants(ToolButton.self)
            for name in names { #expect(buttons.first { $0.title == name }?.look == .named, "\(id) \(name)") }
            #expect(Screen.faults(in: dialog.view).isEmpty)
            dialog.close()
        }
    }

    @Test("글자 색의 띠는 어두운 화면에서도 보인다")
    func darkSwatch() throws {
        let field = ColorField("글자 색", icon: .symbol("character")) { _ in }
        field.show("#000000")
        let surface = Surface(Palette.chrome)
        surface.frame = CGRect(x: 0, y: 0, width: 34, height: 26)
        surface.addSubview(field)
        surface.appearance = NSAppearance(named: .darkAqua)
        let image = try Screen.shoot(surface, "그림-어두운 글자 색")
        // 띠는 x 5~21, 위에서 18~21pt에 있다. 그 둘레에 바탕보다 밝은 선이 있어야 한다.
        let ground = try #require(image.colorAt(x: 2, y: 2)).brightnessComponent
        let edge = (34...44).compactMap { image.colorAt(x: 26, y: $0)?.brightnessComponent }.max() ?? 0
        #expect(edge > ground + 0.3, "\(edge) \(ground)")
    }

    @Test("안내하는 글, 빈 체크 상자의 둘레, 고른 장은 밝고 어두운 화면에서 바탕과 구별된다")
    func contrastOfQuietParts() throws {
        for (name, look) in Screen.appearances {
            let look = try #require(NSAppearance(named: look))
            let color = { (own: NSColor) in Palette.resolved(own, look) }
            let (field, panel, chrome) = (color(Palette.field), color(Palette.panel), color(Palette.chrome))
            #expect(Contrast.ratio(color(Palette.placeholder), field) >= 4.5, "\(name)")
            for back in [panel, chrome] { #expect(Contrast.ratio(Contrast.over(color(Palette.checkBorder), field), back) >= 3, "\(name)") }
            if name == "dark" { #expect(Contrast.ratio(color(Palette.chosenTab), Contrast.over(color(Palette.hover), panel)) > 1.5) }
        }
    }

    @Test("안내하는 글과 꺼진 칸의 값은 넣은 값보다 뚜렷이 옅다")
    func quietText() throws {
        let filled = TextBox("값", width: 160) { _ in }, hint = TextBox("안내", placeholder: "이름으로 채울 때 사용합니다", width: 160) { _ in }
        filled.text = "이름으로 채울 때 사용합니다"
        let off = NumberField("꺼진 값", unit: .millimeter, range: 0...100, width: 160, refusal: .clamps) { _ in }
        off.show(30)
        off.isEnabled = false
        func darkest(_ view: NSView, _ name: String) throws -> Double {
            let surface = Surface(Palette.field)
            surface.frame = CGRect(x: 0, y: 0, width: 160, height: 26)
            surface.addSubview(view)
            surface.appearance = NSAppearance(named: .aqua)
            let image = try Screen.shoot(surface, "그림-\(name)")
            return (16...240).flatMap { x in (12...40).map { y in image.colorAt(x: x, y: y)?.brightnessComponent ?? 1 } }.min() ?? 1
        }
        // 흰 바탕에서 글자는 0.14, 안내하는 글은 0.45(대비 4.5), 꺼진 글은 0.7쯤이어야 한다(Palette의 값).
        #expect(try darkest(filled, "넣은 값") < 0.3)
        #expect(try darkest(hint, "안내하는 글") > 0.38)
        #expect(try darkest(off, "꺼진 값") > 0.5)
    }

    // MARK: 화면을 읽어 주는 말

    @Test("켜고 끄는 단추와 탭은 처음부터 지금 값을 말하고, 확대 칸은 비율을 말한다")
    func spokenValues() throws {
        #expect(ToolButton("진하게", icon: .symbol("bold"), isToggle: true) { _ in }.accessibilityValue() as? String == "끔")
        #expect(TabStrip(["개요", "쪽"]) { _ in }.accessibilityValue() as? String == "개요")
        let bench = try Bench.report()
        bench.window.perform("view.zoom.actual")
        bench.window.refreshNow()
        #expect(bench.window.workspace.status.percent.input.accessibilityValue() as? String == "100%")
    }

    /// 화면을 읽는 프로그램은 조각의 목록을 받아 두었다가 나중에 하나씩 묻는다. 그때까지 조각이 살아 있어야 하고, 다시 물어도 같은 조각이어야 한다.
    @Test("직접 그린 탭과 스타일과 모눈의 조각마다 이름이 있고, 물은 뒤에도 살아 있으며, 누르면 골라진다")
    func spokenParts() throws {
        let bench = try Bench.report()
        bench.resize(CGSize(width: 1600, height: 760))
        let strip = TabStrip(["개요", "쪽"]) { _ in }
        strip.frame = CGRect(x: 0, y: 0, width: 200, height: 26)
        let grid = PickGrid("모눈", columns: 2, cell: CGSize(width: 20, height: 20), [.init(value: "a", name: "하나") { _, _ in }, .init(value: "b", name: "둘") { _, _ in }]) { _ in }
        let ribbon = bench.window.workspace.ribbon
        let views: [(NSView, [String])] = [(strip, ["개요", "쪽"]), (grid, ["하나", "둘"]), (ribbon, ["홈", "입력"]), (try #require(ribbon.descendant(StyleGallery.self)), ["바탕글", "본문"])]
        for (view, names) in views {
            func parts() -> [NSAccessibilityElement] { (view.accessibilityChildren() ?? []).compactMap { $0 as? NSAccessibilityElement } }
            weak var first: NSAccessibilityElement?
            try autoreleasepool {
                let own = parts()
                #expect(own.prefix(2).map { $0.accessibilityLabel() } == names)
                first = try #require(own.first)
            }
            #expect(first != nil, "\(type(of: view)): 물은 뒤에 사라진다")
            #expect(first === parts().first, "\(type(of: view)): 물을 때마다 다른 것이다")
        }
        #expect(((strip.accessibilityChildren() ?? [])[1] as? NSAccessibilityElement)?.accessibilityPerformPress() == true && strip.selected == 1)
        #expect(((strip.accessibilityChildren() ?? [])[1] as? NSAccessibilityElement)?.accessibilityValue() as? Bool == true)
    }

    /// 제목을 정하지 않은 `NSButton`은 제목이 "버튼"이라, 화면을 읽는 프로그램이 이름 대신 그것을 읽는다.
    @Test("직접 그린 칸들의 제목은 칸의 이름이다")
    func fieldTitles() {
        let fields: [NSButton] = [ColorField("글자 색") { _ in }, FontField("글꼴", width: 100, families: { [] }) { _ in }, ChoiceField("언어", []) { _ in }]
        #expect(fields.map(\.title) == ["글자 색", "글꼴", "언어"])
    }

    @Test("개요, 쪽, 찾은 곳의 목록에서 화살표로 고르고 Return으로 간다")
    func keyboardLists() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        bench.resize(CGSize(width: 1240, height: 760))
        let sidebar = bench.window.workspace.sidebar
        func go(_ row: Int) throws {
            let table = try #require(sidebar.descendants(NSTableView.self).first { !$0.isHiddenOrHasHiddenAncestor })
            table.selectRowIndexes([row], byExtendingSelection: false)
            table.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 0x24)))
        }
        try go(2)
        #expect(bench.session.paragraphText == "세부 추진 계획")
        sidebar.select(.find)
        sidebar.find.start(with: "계획을")
        bench.settle()
        try go(0)
        #expect(bench.session.paragraphText == "계획을 세운다")
    }

    // MARK: 대화상자의 말

    @Test("각도에는 단위가 보이고, 도를 붙여 쳐도 읽는다")
    func degrees() throws {
        let bench = try Bench.report(.object(Report.picture))
        let (dialog, hand) = try open(.object, in: bench)
        #expect(hand.shown("각도") == "0°")
        try hand.set("각도", "30도")
        dialog.confirm()
        #expect(bench.value("object.turn", "degrees") == 30)
    }

    /// 값은 엔진이 빠진 것을 채우는 것과 같다: 선은 0.12mm 검정, 글자의 그림자는 #B2B2B2(한글의 기본값).
    @Test("선이나 그림자를 켜면 그 굵기와 색이 바로 보이고, 보인 대로 문서에 적힌다")
    func newLines() throws {
        let bench = try Bench.report()
        let (columns, one) = try open(.columns, in: bench)
        try one.set("개수", "2")
        try one.set("구분선/종류", "실선")
        #expect(one.shown("구분선/굵기") == "0.12 mm" && one.shown("구분선/색") == "#000000")
        columns.confirm()
        #expect(bench.value("column.format", "set.line.width") == "0.12mm" && bench.value("column.format", "set.line.color") == "#000000")
        let (shape, two) = try open(.charShape, in: bench)
        for name in ["밑줄", "취소선", "그림자"] { try two.set(name) }
        shape.view.select(1)
        let more = Hand(view: shape.view)
        #expect(more.shown("밑줄 색") == "#000000" && more.shown("줄/색") == "#000000" && more.shown("그림자/색") == "#B2B2B2")
        shape.confirm()
        #expect(bench.value("char.format", "set.shadow.color") == "#B2B2B2")
    }

    @Test("바꾼 것을 되돌리지 않는 단추는 취소라고 하지 않는다")
    func closing() throws {
        let bench = try Bench.report()
        let (replace, _) = try open(.replace, in: bench)
        #expect(replace.view.cancel.title == "닫기")
        replace.close()
        let (shape, _) = try open(.charShape, in: bench)
        #expect(shape.view.cancel.title == "취소")
    }

    @Test("암호 풀기는 암호가 걸린 문서에만 있다")
    func unlocking() throws {
        let bench = try Bench.report()
        func has(_ title: String) throws -> Bool {
            let (dialog, _) = try open(.password, in: bench)
            defer { dialog.close() }
            return dialog.view.stops.contains { ($0 as? PushButton)?.title == title }
        }
        #expect(try !has("암호 풀기"))
        try bench.session.setPassword(String(repeating: "x", count: 6))
        #expect(try has("암호 풀기"))
    }

    @Test("읽을 수 없거나 넘치는 수를 친 채 확인하면 닫지 않고 무엇을 넣을지 말한다", arguments: [("엉뚱한 말", "예: 10 pt"), ("9000", "4096 pt")])
    func wrongNumbers(typed: String, hint: String) throws {
        let bench = try Bench.report()
        let (dialog, _) = try open(.charShape, in: bench)
        let size = try #require(dialog.view.form.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "크기" })
        try #require(dialog.view.window).makeFirstResponder(size.input)
        let editor = try #require(size.input.currentEditor() as? NSTextView)
        editor.selectAll(nil)
        editor.insertText(typed, replacementRange: editor.selectedRange())
        dialog.confirm()
        #expect(bench.window.dialog != nil)
        #expect(dialog.view.descendants(NSTextField.self).contains { !$0.isHidden && $0.textColor == Palette.danger && $0.stringValue.contains("크기") && $0.stringValue.contains(hint) })
        #expect(bench.value("char.format", "set.size") == "10pt")
    }

    @Test("쪽 번호의 부호는 이름으로 보이고, 이름의 한쪽을 지우면 통째로 지워진다")
    func pieces() throws {
        var sent: [String] = []
        let box = TextBox("글") { sent.append($0) }
        box.pieces = [("{pages}", "‹전체 쪽수›"), ("{page}", "‹쪽 번호›")]
        box.text = "- {page} / {pages} -"
        #expect(box.input.stringValue == "- ‹쪽 번호› / ‹전체 쪽수› -" && box.text == "- {page} / {pages} -")
        func type(_ text: String) -> String {
            box.input.stringValue = text
            box.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
            return sent.last ?? ""
        }
        #expect(type("- ‹쪽 번호 / ‹전체 쪽수› -") == "-  / {pages} -")
        #expect(type("- ‹쪽 번호› / 전체 쪽수› -") == "- {page} /  -")
        // 사람이 친 같은 괄호는 건드리지 않는다.
        box.text = "‹기획팀› {page} 홈 › 문서"
        #expect(type("‹기획팀› ‹쪽 번호› 홈 › 문서!") == "‹기획팀› {page} 홈 › 문서!")
        #expect(type("‹기획팀› ‹쪽 번호 홈 › 문서!") == "‹기획팀›  홈 › 문서!")
        #expect(type("새로 친 글") == "새로 친 글")
        // 이름의 안쪽에 친 글은 남고, 커서는 지운 자리에 있다.
        let own = try #require(TextBox.mended("- ‹쪽 번호› / ‹전체 쪽수› -", "- ‹쪽 번호 / ‹전체 쪽수› -", ["‹전체 쪽수›", "‹쪽 번호›"]))
        #expect(own.text == "-  / ‹전체 쪽수› -" && own.caret == 2)
        let typed = try #require(TextBox.mended("가‹쪽 번호›나", "가‹쪽ㅋ 번호›나", ["‹쪽 번호›"]))
        #expect(typed.text == "가ㅋ나" && typed.caret == 2)
    }

    @Test("한컴의 말로 부른다: 문서 정보의 키워드, 목록을 없애는 단추")
    func words() throws {
        let bench = try Bench.report()
        let (information, _) = try open(.information, in: bench, tab: 1)
        #expect(texts(information.view.form).contains("키워드"))
        information.close()
        let (numbering, _) = try open(.numbering, in: bench)
        #expect(numbering.view.stops.contains { ($0 as? PushButton)?.title == "글머리표·번호 제거" })
        numbering.close()
        #expect(StartView(recents: []).descendants(PushButton.self).map(\.title) == ["문서 열기…"], "연 것이 없는데 ‘다른’ 문서라고 하지 않는다")
    }

    @Test("수식의 속성에는 수식에 할 수 있는 것만 있다")
    func equation() throws {
        let bench = Bench(try EngineSession(opening: fixture("equation.hwpx")))
        let object = try #require(bench.session.geometry(ofPage: 0)?.objects.first { $0.kind == "equation" })
        try bench.pick(.object(object.object))
        let (dialog, _) = try open(.object, in: bench)
        #expect(dialog.view.spec.title == "수식 속성" && dialog.view.spec.tabs.map(\.title) == ["배치", "캡션"])
        dialog.confirm()
        #expect(bench.window.dialog == nil && bench.session.state?.modified == false)
    }

    // MARK: 길고 많은 것

    @Test("스타일 목록은 지금 스타일이 보이는 곳에서 열린다")
    func currentStyleIsVisible() throws {
        let bench = try Bench.report()
        for number in 1...30 { bench.window.run(EngineCall(.styleCreate) { ["name": .string("새 스타일 \(number)"), "like": .string($0.place.from)] }) }
        bench.window.run(EngineCall(.styleApply, with: ["style": "새 스타일 30"]))
        let (dialog, _) = try open(.styles, in: bench)
        dialog.view.layoutSubtreeIfNeeded()
        let grid = try #require(dialog.view.form.descendant(PickGrid.self))
        let index = try #require(bench.session.styles.firstIndex { $0.name == "새 스타일 30" })
        // 칸 하나의 높이 24에 사이 4
        let place = CGRect(x: 0, y: CGFloat(index) * 28, width: grid.bounds.width, height: 24)
        #expect(grid.enclosingScrollView!.documentVisibleRect.contains(place), "\(grid.enclosingScrollView!.documentVisibleRect) \(place)")
        try Screen.shoot(dialog.view, "대화상자-긴 스타일 목록")
    }

    /// 마우스를 연결하면 macOS는 자리를 차지하는 막대를 늘 보인다.
    @Test("스크롤 막대가 늘 보여도 스타일 목록과 속성 패널의 오른쪽이 가려지지 않는다")
    func scrollBarsKeepOut() throws {
        let bench = try Bench.shown(ViewOptions(layout: .ribbon, inspector: true), size: CGSize(width: 1240, height: 420), appearance: .aqua)
        let (dialog, _) = try open(.styles, in: bench)
        let inspector = bench.window.workspace.inspector
        for (name, root) in [("스타일", dialog.view.form as NSView), ("속성 패널", inspector)] {
            let scroll = try #require(root.descendant(NSScrollView.self))
            (scroll.scrollerStyle, scroll.autohidesScrollers) = (.legacy, false)
            scroll.tile()
            root.layoutSubtreeIfNeeded()
            let content = try #require(scroll.documentView), room = scroll.contentView.bounds.width
            let reach = (content as? PickGrid).map(\.bounds.width) ?? content.descendants(NSControl.self).filter { !$0.isHiddenOrHasHiddenAncestor }.map { $0.convert($0.bounds, to: content).maxX }.max() ?? 0
            #expect(room < scroll.bounds.width && reach > 100 && reach <= room, "\(name): \(reach) > \(room)")
        }
        try Screen.shoot(inspector, "구석-늘 보이는 막대")
    }

    @Test("사이드바의 목록은 지금 쪽과 지금 제목을 고르고 보이는 곳에 두며, 문서가 바뀌어도 그대로다")
    func sidebarFollows() throws {
        let bench = try Bench.report(.caret("s1/p1@0"))
        let titles = (1...60).map { "제목 \($0)" }
        bench.window.run(EngineCall(.textInsert, with: ["text": .string(titles.joined(separator: "\n") + "\n")]))
        try bench.session.run([EngineOperation("style.apply", ["from": "s1/p1", "to": "s1/p60", "style": "개요 1"]), EngineOperation("para.format", ["from": "s1/p1", "to": "s1/p60", "set": ["page_break_before": true]])])
        bench.resize(CGSize(width: 1240, height: 600))
        try bench.session.select(from: "s1/p50@0", to: "s1/p50@0")
        bench.window.refreshNow()
        let sidebar = bench.window.workspace.sidebar
        for pane in [SidebarView.Pane.outline, .pages] {
            sidebar.select(pane)
            let table = try #require(sidebar.descendants(NSTableView.self).first { !$0.isHiddenOrHasHiddenAncestor })
            let current = pane == .outline ? 49 : bench.session.state!.page - 1
            #expect(table.selectedRow == current, "\(pane)")
            #expect(table.enclosingScrollView!.documentVisibleRect.intersects(table.rect(ofRow: current)), "\(pane) \(table.enclosingScrollView!.documentVisibleRect)")
            sidebar.reload()
            #expect(table.selectedRow == current, "\(pane): 다시 읽은 뒤")
        }
    }

    @Test("긴 알림은 확대 도구를 덮지 않고, 다 보지 못하면 도움말로 보인다")
    func longMessage() throws {
        let bench = try Bench.report()
        bench.resize(CGSize(width: 900, height: 600))
        let status = bench.window.workspace.status
        func shoot(_ text: String) throws -> NSBitmapImageRep {
            status.say(text, isUrgent: true)
            return try Screen.shoot(status, "상태줄-\(text.count)자", scale: 1)
        }
        let long = "저장하지 못했습니다: " + String(repeating: "다른 프로그램이 이 파일을 고치고 있습니다. ", count: 8)
        let (short, wide) = (try shoot("짧은 말"), try shoot(long))
        // 확대 도구는 축소 단추부터 오른쪽 끝까지다.
        let left = try #require(status.descendants(ToolButton.self).first { $0.title == "축소" }).frame.minX
        for x in stride(from: Int(left), to: Int(status.bounds.width), by: 1) {
            for y in 0..<short.pixelsHigh { #expect(short.colorAt(x: x, y: y) == wide.colorAt(x: x, y: y)) ; if short.colorAt(x: x, y: y) != wide.colorAt(x: x, y: y) { return } }
        }
        #expect(status.toolTip == long)
        status.say("짧은 말")
        #expect(status.toolTip == nil)
    }

    @Test("찾은 곳의 앞뒤가 잘렸으면 줄임표를 붙인다")
    func cutSnippets() throws {
        let bench = try Bench.report()
        bench.window.perform("edit.find")
        let pane = bench.window.workspace.sidebar.find
        pane.start(with: "문서")
        bench.resize(CGSize(width: 1240, height: 760))
        let shown = pane.descendants(NSTextField.self).map(\.stringValue).filter { $0.contains("문서") && $0.count > 10 }
        // 첫 것의 앞은 문단의 처음까지 12글자가 안 되고, 셋째 것의 앞은 더 있다.
        #expect(shown.contains { $0.hasPrefix("우리 기관") } && shown.contains { $0.hasPrefix("…") }, "\(shown)")
        #expect(shown.contains { $0.hasPrefix("문서를 받은") && $0.hasSuffix("…") }, "\(shown)")
        pane.start(with: "세운다")
        bench.settle()
        #expect(pane.descendants(NSTextField.self).contains { $0.stringValue == "계획을 세운다" }, "문단의 처음부터 끝까지 다 보이면 붙이지 않는다")
    }
}

/// 상태만 주고 아무것도 하지 않는 창의 대역. 고칠 수 없는 문서는 저장소에 둘 수 있는 것이 없다.
@MainActor
private final class SilentHost: CommandHost {
    let state: DocumentState
    let keymap = Keymap()
    let fonts = FontCatalog()
    init(_ state: DocumentState) { self.state = state }
    func perform(_ id: CommandID) {}
    func run(_ call: EngineCall) {}
}
