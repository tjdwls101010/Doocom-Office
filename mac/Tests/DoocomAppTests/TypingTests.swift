import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 실제 입력기가 보내는 차례대로 `NSTextInputClient`를 불러, 창 없이 입력을 시험한다. 다른 앱들에서 실제로 보고된 한글 입력 버그의 목록이다.
@MainActor
struct TypingTests {
    let view: PageView
    let session: EngineSession

    init() throws {
        let fixture = URL(filePath: #filePath).appending(path: "../../../../tests/fixtures/typing.hwpx").standardized
        session = try EngineSession(opening: fixture)
        view = PageView(session: session)
        view.setFrameSize(NSSize(width: 900, height: 900))
        // "라마바" 문단의 처음으로 간다.
        while session.paragraphText != "라마바" { session.move(.down, extending: false) }
        session.move(.lineStart, extending: false)
    }

    private let anywhere = NSRange(location: NSNotFound, length: 0)

    private func compose(_ steps: String...) {
        for text in steps {
            view.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0), replacementRange: anywhere)
        }
    }

    private func commit(_ text: String) { view.insertText(text, replacementRange: anywhere) }

    private func press(_ selector: Selector) { view.doCommand(by: selector) }

    @Test("영문 뒤에 한글로 바꾸면 첫 글자부터 조합된다")
    func firstLetterAfterSwitching() {
        commit("a")
        compose("ㅎ", "하", "한")
        #expect(view.markedRange() == NSRange(location: 1, length: 1))
        commit("한")
        #expect(session.paragraphText == "a한라마바")
        #expect(!view.hasMarkedText())
    }

    @Test("받침이 다음 글자로 넘어가도 글자를 잃거나 겹치지 않는다")
    func finalConsonants() {
        // "한글": 글자가 바뀔 때 앞 글자를 확정하고 새 조합을 시작한다.
        compose("ㅎ", "하", "한"); commit("한"); compose("ㄱ", "그", "글"); commit("글")
        #expect(session.paragraphText == "한글라마바")
        // "받침"
        compose("ㅂ", "바", "받"); commit("받"); compose("ㅊ", "치", "침"); commit("침")
        #expect(session.paragraphText == "한글받침라마바")
        // "가시": "갓"까지 조합하다가 모음이 오면 "가"를 확정하고 "시"를 조합한다.
        compose("ㄱ", "가", "갓"); commit("가"); compose("시"); commit("시")
        #expect(session.paragraphText == "한글받침가시라마바")
        #expect(session.undo())
        #expect(session.paragraphText == "라마바", "이어서 친 글은 되돌리기 한 번이다")
    }

    @Test("조합하는 동안 문서와 되돌리기 기록은 그대로다")
    func composingLeavesNoHistory() throws {
        compose("ㅎ", "하", "한")
        let state = try #require(session.state)
        #expect(!state.modified && !state.canUndo)
        #expect(session.paragraphText == "라마바")
        #expect(session.composingAreas.count == 1)
    }

    @Test("마지막 자모까지 지우면 조합이 사라진다")
    func deletingTheLastJamo() {
        compose("ㅎ", "하", "ㅎ", "")
        #expect(!view.hasMarkedText())
        #expect(session.state?.modified == false)
        press(#selector(NSResponder.moveRight(_:)))
        #expect(view.selectedRange() == NSRange(location: 1, length: 0))
    }

    @Test("조합 중에 다른 곳을 누르면 있던 자리에 확정된다")
    func clickWhileComposing() throws {
        compose("ㅎ", "하", "한")
        let top = view.pageFrames[0].origin
        let click = try #require(NSEvent.mouseEvent(
            with: .leftMouseDown, location: NSPoint(x: top.x + 300, y: -(top.y + 200)), modifierFlags: [], timestamp: 0,
            windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
        view.mouseDown(with: click)
        #expect(!view.hasMarkedText())
        #expect(session.paragraphText != "한라마바", "커서는 누른 문단으로 갔다")
        session.undo()
        #expect(session.state?.modified == false, "확정은 되돌리기 한 번이다")
    }

    @Test("조합 중에 모두 선택하거나 창을 떠나면 확정된다")
    func selectAllAndFocusLoss() {
        compose("ㅎ", "하", "한")
        view.selectAll(nil)
        #expect(!view.hasMarkedText() && !session.selectionAreas.isEmpty)
        session.undo()
        while session.paragraphText != "라마바" { session.move(.down, extending: false) }
        compose("ㄱ", "그", "글")
        _ = view.resignFirstResponder()
        #expect(!view.hasMarkedText())
        #expect(session.paragraphText.contains("글"))
    }

    @Test("조합 중에 Return을 누르면 확정한 뒤 문단을 나눈다")
    func returnWhileComposing() throws {
        let before = try #require(session.state?.characters)
        compose("ㅎ", "하", "한")
        commit("한")
        press(#selector(NSResponder.insertNewline(_:)))
        #expect(session.paragraphText == "라마바")
        session.move(.left, extending: false)
        #expect(session.paragraphText == "한")
        #expect(session.state?.characters == before + 1)
    }

    @Test("문장 가운데와 이모지 옆에 넣어도 뒤 글자가 밀릴 뿐이다")
    func insideTextAndNextToEmoji() {
        press(#selector(NSResponder.moveRight(_:)))
        compose("ㅎ", "하", "한"); commit("한")
        #expect(session.paragraphText == "라한마바")
        while !session.paragraphText.contains("😀") { session.move(.down, extending: false) }
        let emoji = (session.paragraphText as NSString).range(of: "😀")
        session.selectInParagraph(NSRange(location: NSMaxRange(emoji), length: 0))
        compose("ㄱ", "그", "글"); commit("글")
        #expect(session.paragraphText == "사이에 😀글 이모지")
        press(#selector(NSResponder.deleteBackward(_:)))
        press(#selector(NSResponder.deleteBackward(_:)))
        #expect(session.paragraphText == "사이에  이모지")
    }

    @Test("한자 변환처럼 입력기가 이미 있는 글을 바꿀 수 있다")
    func replacingExistingText() {
        view.insertText("馬", replacementRange: NSRange(location: 1, length: 1))
        #expect(session.paragraphText == "라馬바")
        #expect(view.attributedSubstring(forProposedRange: NSRange(location: 0, length: 9), actualRange: nil)?.string == "라馬바")
    }

    @Test("선택한 글 위에서 조합하면 바꿔 친다")
    func composingOverSelection() {
        press(#selector(NSResponder.moveRightAndModifySelection(_:)))
        press(#selector(NSResponder.moveRightAndModifySelection(_:)))
        #expect(view.selectedRange() == NSRange(location: 0, length: 2))
        compose("ㅎ", "하"); commit("하")
        #expect(session.paragraphText == "하바")
        session.undo()
        #expect(session.paragraphText == "라마바")
    }

    /// macOS의 두벌식은 조합 중인 글자를 표시(marked text)로 주지 않고, 자모를 넣은 뒤 그 글자를 바꿔 넣기를 되풀이한다. 실제 키를 보내 적은 차례 그대로다(macOS 26, 2026-12-24). `nil`은 바꿀 곳이 없는 것이다.
    private func type(_ steps: [(String, Int?)]) {
        for (text, replaced) in steps {
            view.insertText(text, replacementRange: replaced.map { NSRange(location: $0, length: 1) } ?? anywhere)
        }
    }

    @Test("실제 입력기의 차례로 친 글은 한 번에 되돌려진다")
    func undoWhatTheInputMethodReplaced() {
        // 라마바의 처음에서 "안녕하"
        type([("ㅇ", nil), ("아", 0), ("안", 0), ("안", 0), ("ㄴ", nil), ("녀", 1), ("녕", 1), ("녕", 1), ("ㅎ", nil), ("하", 2)])
        #expect(session.paragraphText == "안녕하라마바")
        view.undo(nil)
        #expect(session.paragraphText == "라마바")
        view.redo(nil)
        #expect(session.paragraphText == "안녕하라마바")
    }

    @Test("방금 친 한글을 실제 입력기의 차례로 지워도 ⌘Z 한 번에 온전히 돌아온다")
    func undoWhatTheInputMethodErased() {
        let old = PageView.isErasing
        defer { PageView.isErasing = old }
        type([("ㅎ", nil), ("하", 0), ("한", 0), ("한", 0), ("ㄱ", nil), ("그", 1), ("글", 1)])
        PageView.isErasing = { true }
        type([("그", 1), ("ㄱ", 1), ("ㄱ", 1)])
        for _ in 0..<2 { press(#selector(NSResponder.deleteBackward(_:))) }
        #expect(session.paragraphText == "라마바")
        view.undo(nil)
        #expect(session.paragraphText == "한글라마바" && view.selectedRange() == NSRange(location: 2, length: 0))
        view.undo(nil)
        #expect(session.paragraphText == "라마바")
        // "가바"를 칠 때도 '갑'이 '가'로 줄지만 지운 것이 아니다.
        PageView.isErasing = { false }
        type([("ㄱ", nil), ("가", 0), ("갑", 0), ("가", 0), ("바", nil)])
        #expect(session.paragraphText == "가바라마바")
        view.undo(nil)
        #expect(session.paragraphText == "라마바")
    }

    @Test("고른 글을 실제 입력기의 차례로 바꿔 쳐도 한 번에 되돌려진다")
    func undoReplacingSelection() {
        session.move(.right, extending: false)
        session.move(.right, extending: true)
        session.move(.right, extending: true)
        type([("ㅅ", nil), ("새", 1)])
        #expect(session.paragraphText == "라새")
        view.undo(nil)
        #expect(session.paragraphText == "라마바")
    }
}
