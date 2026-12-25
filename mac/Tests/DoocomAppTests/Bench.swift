import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 엔진으로 만든 보고서. 스타일, 표, 그림, 도형, 각주, 번호 목록, 머리말이 하나씩 있다. 글은 모두 이 저장소에서 썼다.
@MainActor
enum Report {
    /// 시험이 가리키는 곳들
    static let body = "s1/p3", heading = "s1/p2", title = "s1/p1", table = "s1/p7/t1", picture = "s1/p10/o1", box = "s1/p9/o1"

    static func make() throws -> EngineSession {
        let session = try EngineSession(newDocument: "hwpx")
        func run(_ name: String, _ params: [String: JSONValue]) throws { try session.run([EngineOperation(name, params)]) }
        let lines = [
            "2026년 사업 추진 계획", "사업 개요", "우리 기관은 한글 문서를 Mac에서 열고 고치고 저장하는 편집기를 만들어 일상 문서 작업을 끝까지 마칠 수 있게 한다. 이 문단은 여러 줄에 걸쳐 이어지도록 길게 썼다.", "추진 배경",
            "지금까지는 Mac에서 한글 문서를 고치려면 다른 컴퓨터를 빌려야 했다. English words와 1234 같은 숫자도 섞어 둔다.", "세부 추진 계획", "", "기대 효과", "문서를 받은 자리에서 바로 고쳐 돌려보낼 수 있다.", "",
            "계획을 세운다", "만들고 시험한다", "고쳐서 내놓는다",
        ]
        try run("text.insert", ["at": "s1/p1", "text": .string(lines.joined(separator: "\n"))])
        try run("char.format", ["from": "s1/p1", "to": "s1/p1", "set": ["size": "20pt", "bold": true]])
        try run("para.format", ["from": "s1/p1", "to": "s1/p1", "set": ["alignment": "center", "space_after": "10pt"]])
        for (at, style) in [("s1/p2", "개요 1"), ("s1/p4", "개요 2"), ("s1/p6", "개요 1"), ("s1/p8", "개요 1")] { try run("style.apply", ["from": .string(at), "to": .string(at), "style": .string(style)]) }
        for at in ["s1/p2", "s1/p6", "s1/p8"] { try run("char.format", ["from": .string(at), "to": .string(at), "set": ["size": "14pt", "bold": true]]) }
        try run("list.number", ["from": "s1/p11", "to": "s1/p13"])
        try run("picture.insert", ["at": "s1/p10", "data": .string(png), "width": "50mm", "height": "25mm", "caption": "추진 체계"])
        try run("shape.insert", ["at": "s1/p9", "kind": "rectangle", "width": "40mm", "height": "15mm", "as_character": false])
        try run("table.create", ["at": "s1/p7", "rows": 3, "columns": 4, "header": true, "text": [["구분", "1분기", "2분기", "비고"], ["설계", "완료", "", ""], ["개발", "", "진행", ""]]])
        try run("cell.format", ["table": "s1/p7/t1", "cells": "r1c1:r1c4", "set": ["fill": "#E8EEF9"]])
        try run("note.insert", ["at": "s1/p3@5", "kind": "footnote", "text": "각주의 글이다."])
        try run("page.header", ["at": "s1/p1", "text": "사업 추진 계획", "alignment": "right"])
        try session.select(from: "s1/p3@0", to: "s1/p3@0")
        return session
    }

    /// 파란 바탕에 흰 띠가 있는 그림. 파일로 두지 않고 그때그때 만든다.
    static let png: String = {
        let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 200, pixelsHigh: 100, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
        NSColor(srgbRed: 0.16, green: 0.42, blue: 0.86, alpha: 1).setFill()
        CGRect(x: 0, y: 0, width: 200, height: 100).fill()
        NSColor.white.setFill()
        for x in stride(from: 20, to: 200, by: 60) { CGRect(x: x, y: 30, width: 40, height: 40).fill() }
        NSGraphicsContext.restoreGraphicsState()
        return image.representation(using: .png, properties: [:])!.base64EncodedString()
    }()
}

/// 진짜 엔진과 진짜 문서에 이은 창 하나
@MainActor
struct Bench {
    let window: DocumentWindowController
    var session: EngineSession { window.session }
    var page: PageView { window.pageView }

    init(_ session: EngineSession, view: ViewOptions = ViewOptions(), zoom: Double = 1) {
        // 앱 객체가 없으면 단추가 동작을 보내지 못한다. 시험의 차례에 따라 아직 없을 수 있다.
        _ = NSApplication.shared
        // 시험의 창은 화면에 없다. 쓰는 창의 모습을 보는 것이 보통이다.
        Activity.isActive = { _ in true }
        // 돌리는 Mac의 설정에 따라 초점의 차례가 달라지지 않게 한다.
        KeyboardNavigation.isOn = { false }
        let preferences = Preferences(store: nil)
        (preferences.view, preferences.zoom) = (view, zoom)
        window = DocumentWindowController(session: session, preferences: preferences)
        window.window?.makeFirstResponder(window.pageView)
    }

    /// 이미 만든 창
    init(showing window: DocumentWindowController) { self.window = window }

    /// 보고서를 열고 한 곳을 고른 창
    static func report(_ pick: Pick = .text(Report.body, 0, 5)) throws -> Bench {
        let own = Bench(try Report.make())
        try own.pick(pick)
        return own
    }

    enum Pick {
        case text(String, Int, Int)
        case span(String, String)
        case caret(String)
        case cells(String)
        case object(String)
    }

    func pick(_ pick: Pick) throws {
        switch pick {
        case .text(let at, let from, let to): try session.select(from: "\(at)@\(from)", to: "\(at)@\(to)")
        case .span(let from, let to): try session.select(from: from, to: to)
        case .caret(let at): try session.select(from: at, to: at)
        case .cells(let cells): try session.selectCells(cells, of: Report.table)
        case .object(let object):
            let places = (0..<session.pageCount).compactMap { page in session.geometry(ofPage: page)?.objects.first { $0.object == object }.map { (page, $0.rect) } }
            let (number, rect) = try #require(places.first)
            #expect(session.selectObject(onPage: number, at: CGPoint(x: rect.midX, y: rect.midY)))
        }
        page.refresh(scrollToCaret: false)
        window.refreshNow()
    }

    /// 고른 곳에서 명령의 지금 값
    func value(_ command: String, _ path: String) -> JSONValue? { (try? session.properties(of: command))?[path] }

    /// 문서에서 물어 볼 수 있는 모든 것. 무엇이 바뀌었는지와 되돌아왔는지를 견준다.
    func snapshot() throws -> [String: JSONValue] {
        let place = try #require(session.place)
        let cells = session.context?.selected.cells
        let picked = session.context?.isObjectPicked == true ? session.context?.object?.object : nil
        var out: [String: JSONValue] = [:]
        func keep(_ name: String, _ value: JSONValue, _ prefix: String = "") {
            if case .object(let inner) = value, !inner.isEmpty { inner.forEach { keep("\(name).\($0)", $1) } } else { out[name] = value }
        }
        let commands = [
            "char.format", "para.format", "list.number", "list.bullet", "list.outline", "table.format", "table.resize", "table.resize_columns", "table.resize_rows", "cell.format", "cell.border", "object.format", "object.resize",
            "object.turn", "object.caption", "shape.format", "picture.format", "picture.crop", "page.setup", "section.format", "column.format", "page.number", "page.hide", "number.restart", "document.information", "field.format",
        ]
        for command in commands {
            guard let own = try? session.properties(of: command) else { continue }
            keep(command, own.params["set"] ?? own.params)
            if let details = own.details { keep(command, details) }
            out[command + " 섞임"] = .array(own.mixed.sorted().map(JSONValue.string))
        }
        for kind in ["footnote", "endnote"] { keep("note.\(kind)", try session.noteProperties(kind)["set"] ?? .null) }
        out["스타일"] = session.formats?.style.map(JSONValue.string) ?? .null
        out["목록"] = session.formats?.list.map(JSONValue.string) ?? .null
        out["필드"] = .array(session.fields.map { .string("\($0.at) \($0.kind) \($0.name) \($0.text) \($0.link ?? "") \($0.target ?? "")") })
        out["글"] = .array(session.paragraphs.map { .string("\($0.at) \($0.text)") })
        // 고르지 않은 곳도 그대로인지 본다.
        try session.select(from: "s1/p5@0", to: "s1/p5@5")
        if let far = session.formats { keep("먼 글", far.char.params); keep("먼 문단", far.para.params) }
        if let picked { try? pick(.object(picked)) } else if let cells, let table = session.context?.table ?? Optional(Report.table) { try? session.selectCells(cells, of: table) } else { try? session.select(from: place.from, to: place.to) }
        return out
    }

    /// 두 모습에서 다른 것의 이름
    static func changes(_ a: [String: JSONValue], _ b: [String: JSONValue]) -> [String] { Set(a.keys).union(b.keys).filter { a[$0] != b[$0] }.sorted() }
}

/// 사람이 하듯 대화상자의 칸을 찾아 고친다. 칸은 화면을 읽어 줄 때의 이름으로 찾는다.
@MainActor
struct Hand {
    let view: DialogView

    private func all<V: NSView>(_ type: V.Type, in root: NSView? = nil) -> [V] {
        let root = root ?? view.form
        return ((root as? V).map { [$0] } ?? []) + root.subviews.flatMap { all(type, in: $0) }
    }

    private func find<V: NSView>(_ type: V.Type, _ name: String, _ number: Int = 0) -> V? {
        // `묶음/칸`이면 그 이름의 묶음 안에서만 찾는다.
        let parts = name.split(separator: "/", maxSplits: 1).map(String.init)
        let group = parts.count == 2 ? all(NSView.self).first { !$0.isHiddenOrHasHiddenAncestor && $0.accessibilityLabel() == parts[0] } : nil
        let name = group == nil ? name : parts[1]
        let own = all(type, in: group).filter { !$0.isHiddenOrHasHiddenAncestor && ($0.accessibilityLabel() == name || ($0 as? NSButton)?.title == name || ($0 as? NumberField)?.input.accessibilityLabel() == name || ($0 as? TextBox)?.input.accessibilityLabel() == name) }
        return own.indices.contains(number) ? own[number] : nil
    }

    /// 칸에 지금 보이는 것
    func shown(_ name: String, _ number: Int = 0) -> String? {
        if let own = find(NumberField.self, name, number) { return own.input.stringValue }
        if let own = find(TextBox.self, name, number) { return own.text }
        if let own = find(CheckBox.self, name, number) { return own.state == .on ? "켬" : own.state == .mixed ? "섞임" : "끔" }
        if let own = find(ChoiceField.self, name, number) { return own.accessibilityValue() as? String }
        if let own = find(ColorField.self, name, number) { return own.value ?? "" }
        if let own = find(FontField.self, name, number) { return own.value ?? "" }
        if let own = find(ToolButton.self, name, number) { return own.state == .on ? "켬" : "끔" }
        if let own = find(PickGrid.self, name, number) { return own.accessibilityValue() as? String ?? "" }
        return nil
    }

    /// 칸을 고친다. 숫자와 글은 친 것으로, 고르는 것은 보이는 이름으로 한다. 꺼진 칸이면 실패로 본다.
    func set(_ name: String, _ text: String = "", _ number: Int = 0) throws {
        if let own = find(NumberField.self, name, number) {
            #expect(own.isEnabled, "\(name) 칸이 꺼져 있다")
            own.input.stringValue = text
            own.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
        } else if let own = find(TextBox.self, name, number) {
            #expect(own.isEnabled, "\(name) 칸이 꺼져 있다")
            own.input.stringValue = text
            own.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
        } else if let own = find(ChoiceField.self, name, number) {
            #expect(own.isEnabled, "\(name) 칸이 꺼져 있다")
            own.choose(try #require(own.options.first { $0.title == text }, "\(name)에 \(text)가 없다").value)
        } else if let own = find(ColorField.self, name, number) { own.choose(text) } else if let own = find(FontField.self, name, number) { own.choose(text) } else if let own = find(PickGrid.self, name, number) {
            let cell = (own.accessibilityChildren() ?? []).compactMap { $0 as? NSAccessibilityElement }.first { $0.accessibilityLabel() == text }
            #expect(try #require(cell, "\(name)에 \(text)가 없다").accessibilityPerformPress())
        } else {
            let own = try #require(find(NSButton.self, name, number), "\(name)이라는 칸이 없다")
            #expect(own.isEnabled, "\(name) 단추가 꺼져 있다")
            own.press()
        }
    }
}

extension DialogView {
    /// 지금 보이는 아래 왼쪽 단추들
    var shownExtras: [String] { stops.compactMap { $0 as? PushButton }.filter { !$0.isHidden && spec.extras.map { $0.title(model) }.contains($0.title) && $0 !== confirm }.map(\.title) }
}
