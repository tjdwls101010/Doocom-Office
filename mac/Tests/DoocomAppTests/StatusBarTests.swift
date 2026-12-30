import AppKit
import Testing

@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 상태줄의 보기 단추들
@MainActor
@Suite(.serialized)
struct StatusBarTests {
    private func shown(_ status: StatusBarView) -> [NSView] { status.subviews.filter { !$0.isHidden && !$0.frame.isEmpty } }

    @Test("어느 폭에서도 겹치거나 잘리지 않고, 좁아지면 맞춤 셋부터 숨는다. 글자 수와 저장 시각이 먼저 숨는다")
    func widths() throws {
        let old = Updates.shared
        defer { Updates.shared = old }
        let updates = Updates(store: nil, version: "0.4.1")
        Updates.shared = updates
        let long = "두컴 AI를 잠시 접었습니다. 윈도우를 넓히거나 사이드바를 닫으면 함께 보입니다"
        for isBusy in [false, true] {
            updates.note(isBusy ? Release(version: "0.5.0", news: "") : nil)
            var folds: [Int] = []
            for width in [640, 760, 900, 1240, 1920] as [CGFloat] {
                let bench = try Bench.report()
                let status = bench.window.workspace.status
                bench.resize(CGSize(width: width, height: 600))
                bench.window.refreshNow()
                var state = bench.window.stateNow
                state.assist.left = isBusy ? 12 : 0
                if isBusy { state.missingFonts = (0..<3).map { MissingFont(font: "\($0)", drawnWith: nil, from: "s1/p1", to: "s1/p1") } }
                state.saved = .now
                if isBusy { state.picked = SelectionCount(characters: 1_234_567, charactersWithoutSpaces: 1_000_000) }
                status.update(state)
                for message in [nil, long] {
                    status.say(message)
                    status.layoutSubtreeIfNeeded()
                    let own = shown(status)
                    let left = own.map(\.frame.minX).min() ?? 0
                    for part in spoken(status) { #expect(part.accessibilityFrameInParentSpace().maxX <= left, "\(width): \(part.accessibilityLabel() ?? "")이 단추에 닿는다") }
                    for (index, one) in own.enumerated() {
                        #expect(one.frame.minX >= 0 && one.frame.maxX <= status.bounds.width, "\(width) \(one)")
                        for other in own.dropFirst(index + 1) { #expect(!one.frame.insetBy(dx: 0.5, dy: 0.5).intersects(other.frame.insetBy(dx: 0.5, dy: 0.5)), "\(width): \((one as? NSButton)?.title ?? "칸") \((other as? NSButton)?.title ?? "칸")") }
                    }
                    try Screen.shoot(status, "상태줄-\(Int(width))-\(isBusy ? "붐빔" : "보통")\(message == nil ? "" : "-알림")")
                }
                let titles = own(status)
                let hasFits = titles.contains("쪽 맞춤"), hasPages = titles.contains("두 쪽")
                #expect(!hasFits || hasPages, "맞춤이 먼저 숨는다")
                #expect(titles.contains("축소") && titles.contains("확대"))
                folds.append((hasFits ? 0 : 1) + (hasPages ? 0 : 1))
            }
            #expect(folds == folds.sorted(by: >) && folds.last == 0 && folds[3] == 0, "\(folds)")
        }
    }

    private func spoken(_ status: StatusBarView) -> [NSAccessibilityElement] { (status.accessibilityChildren() ?? []).compactMap { $0 as? NSAccessibilityElement } }

    @Test("글을 고르면 그 글자 수가 보이고, 놓으면 문서의 글자 수로 돌아온다. 도움말과 화면을 읽어 주는 기능은 자세한 수까지 말한다")
    func picked() throws {
        let bench = try Bench.report(.caret(Report.body))
        bench.resize(CGSize(width: 1240, height: 600))
        let status = bench.window.workspace.status
        func now() -> String {
            bench.window.refreshNow()
            return status.text(.characters)
        }
        func help() throws -> String {
            let part = try #require(spoken(status).first { $0.accessibilityLabel()?.hasPrefix(status.text(.characters)) == true })
            let point = CGPoint(x: part.accessibilityFrameInParentSpace().midX, y: 10)
            return status.view(status, stringForToolTip: 0, point: point, userData: nil)
        }
        let whole = now()
        #expect(whole.hasSuffix("자") && !whole.contains("선택"))
        #expect(try help() == "문서 정보와 통계 보기")
        // "지금까지는 Mac"
        try bench.pick(.text("s1/p5", 0, 9))
        #expect(now() == "9자 선택")
        #expect(try help() == "공백 제외 8자 · 원고지 1장\n문서 전체 \(whole)")
        #expect(spoken(status).contains { $0.accessibilityLabel() == "9자 선택, 공백 제외 8자 · 원고지 1장, 문서 전체 \(whole), 문서 정보와 통계 보기" })
        #expect((status.accessibilityValue() as? String)?.contains("9자 선택") == true)
        #expect([0, 1, 200, 201].map(Dialogs.sheets) == ["0장", "1장", "1장", "2장"])
        // 셀 블록은 고른 칸들의 글이다: 구분(2), 1분기(3), 설계(2), 완료(2)
        try bench.pick(.cells("r1c1:r2c2"))
        #expect(now() == "9자 선택")
        // 긴 알림은 줄어들고 고른 글자 수는 남는다. 가장 좁은 윈도우(640)에서는 둘이 다 들어갈 자리가 없어 알림이 이긴다.
        bench.resize(CGSize(width: 860, height: 600))
        status.say("두컴 AI를 잠시 접었습니다. 윈도우를 넓히거나 사이드바를 닫으면 함께 보입니다")
        status.layoutSubtreeIfNeeded()
        #expect(now() == "9자 선택" && spoken(status).contains { $0.accessibilityLabel()?.hasPrefix("9자 선택") == true } && status.toolTip != nil)
        status.say(nil)
        bench.resize(CGSize(width: 1240, height: 600))
        try bench.pick(.object(Report.picture))
        #expect(now() == whole, "개체는 글이 아니다")
        try bench.pick(.text("s1/p5", 0, 9))
        bench.window.perform("view.pages.all")
        #expect(now() == whole, "모든 쪽 보기에서는 고른 글이 보이지 않는다")
    }

    private func own(_ status: StatusBarView) -> [String] { shown(status).compactMap { ($0 as? ToolButton)?.title } }

    private func button(_ title: String, _ bench: Bench) throws -> ToolButton { try #require(bench.window.workspace.status.descendants(ToolButton.self).first { $0.title == title }) }

    @Test("지금 켜진 것이 눌린 모습이고 화면을 읽어 주는 기능도 안다. 모든 쪽 보기에서 배치를 누르면 본문으로 돌아온다")
    func toggles() throws {
        let bench = try Bench.report()
        bench.resize(CGSize(width: 1500, height: 800))
        func on() throws -> [String] {
            bench.window.refreshNow()
            return try StatusBarView.sets.joined().map { CommandTable[$0].title }.filter { try button($0, bench).accessibilityValue() as? String == "켬" }
        }
        try button("폭 맞춤", bench).press()
        #expect(try on() == ["폭 맞춤", "한 쪽", "연속 스크롤"])
        try button("쪽 맞춤", bench).press()
        try button("두 쪽", bench).press()
        try button("연속 스크롤", bench).press()
        #expect(try on() == ["쪽 맞춤", "두 쪽"] && bench.page.isSpread && bench.page.cells.isOn)
        try button("실제 크기", bench).press()
        #expect(try on() == ["실제 크기", "두 쪽"])
        #expect(try button("실제 크기", bench).toolTip == "실제 크기  ⌘0" && button("확대", bench).toolTip?.contains("⌘") == true && button("축소", bench).toolTip == "축소  ⌘-")
        // 설정에서 바꾼 단축키를 바로 말한다.
        let preferences = bench.window.preferences
        preferences.shortcuts["view.zoom.actual"] = []
        #expect(try button("실제 크기", bench).toolTip == "실제 크기")
        preferences.shortcuts = [:]
        #expect(try button("실제 크기", bench).toolTip == "실제 크기  ⌘0")
        bench.window.perform("view.pages.all")
        #expect(try on().isEmpty && !button("폭 맞춤", bench).isEnabled && button("한 쪽", bench).isEnabled)
        try button("한 쪽", bench).press()
        #expect(!bench.window.options.allPages && !bench.page.isSpread)
    }

    @Test("비율을 직접 치고, 고치지 않고 Return을 누르면 그대로다. 그만두면 본문으로 돌아간다. 범위를 넘으면 끝 값이다")
    func percent() throws {
        let bench = try Bench.report()
        bench.resize(CGSize(width: 1240, height: 800))
        let field = bench.window.workspace.status.percent
        bench.page.setZoom(0.8237)
        bench.window.refreshNow()
        #expect(field.input.stringValue == "82%")
        func press(_ selector: Selector, _ text: String? = nil) {
            bench.window.window?.makeFirstResponder(field.input)
            if let text { field.input.stringValue = text }
            _ = field.control(field.input, textView: NSTextView(), doCommandBy: selector)
        }
        press(#selector(NSResponder.insertNewline(_:)))
        #expect(bench.page.zoom == 0.8237 && bench.window.window?.firstResponder === bench.page)
        press(#selector(NSResponder.insertNewline(_:)), "143")
        #expect(abs(bench.page.zoom - 1.43) < 0.0001 && bench.window.window?.firstResponder === bench.page)
        bench.window.refreshNow()
        press(#selector(NSResponder.cancelOperation(_:)), "300")
        #expect(abs(bench.page.zoom - 1.43) < 0.0001 && field.input.stringValue == "143%")
        press(#selector(NSResponder.insertNewline(_:)), "9000")
        #expect(bench.page.zoom == PageView.zoomRange.upperBound)
        press(#selector(NSResponder.insertNewline(_:)), "1")
        #expect(bench.page.zoom == PageView.zoomRange.lowerBound)
        bench.window.perform("view.pages.all")
        bench.window.refreshNow()
        #expect(field.range.lowerBound == Double(bench.window.workspace.grid.zoomRange.lowerBound * 100) && field.otherMenu?()?.items.map(\.title) == ["확대", "축소"])
        bench.window.leaveAllPages()
        bench.window.refreshNow()
        #expect(field.otherMenu?() == nil)
    }
}
