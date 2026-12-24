import AppKit
import DesignSystem

extension CommandTable {
    static let edit: [Command] = [
        Command("edit.undo", "되돌리기", "Undo", ["실행 취소"], icon: .symbol("arrow.uturn.backward"), .at(.edit, 0), .system(#selector(PageView.undo(_:))), keys: [.mac("⌘Z")], needs: [.undo]),
        Command("edit.redo", "다시 실행", "Redo", [], icon: .symbol("arrow.uturn.forward"), .at(.edit, 0), .system(#selector(PageView.redo(_:))), keys: [.mac("⇧⌘Z")], needs: [.redo]),
        Command("edit.cut", "오려 두기", "Cut", ["잘라내기"], icon: .symbol("scissors"), .at(.edit, 1), .system(#selector(NSText.cut(_:))), keys: [.mac("⌘X")], needs: [.engine(.clipboardPaste), .selection]),
        Command("edit.copy", "복사하기", "Copy", [], icon: .symbol("doc.on.doc"), .at(.edit, 1), .system(#selector(NSText.copy(_:))), keys: [.mac("⌘C")], needs: [.engine(.clipboardPaste), .selection]),
        Command("edit.paste", "붙이기", "Paste", ["붙여넣기"], icon: .symbol("doc.on.clipboard"), .at(.edit, 1), .system(#selector(NSText.paste(_:))), keys: [.mac("⌘V")], needs: [.engine(.clipboardPaste)]),
        Command("edit.paste.text", "글자만 붙이기", "Paste and Match Style", ["골라 붙이기", "텍스트만", "서식 없이"], .at(.edit, 1), .system(#selector(NSTextView.pasteAsPlainText(_:))), keys: [.mac("⌥⇧⌘V")]),
        Command("edit.format.copy", "모양 복사", "Copy Formatting", ["서식 복사", "모양 붙이기"], icon: .symbol("paintbrush"), .at(.edit, 2), .screen(.copyFormat), keys: [.hancom("⌥C")], needs: [.engine(.charShape), .engine(.paraShape)]),
        Command("edit.delete", "지우기", "Delete", ["삭제"], .at(.edit, 2), .system(#selector(NSText.delete(_:))), needs: [.selection]),
        Command("edit.select-all", "모두 선택", "Select All", ["전체 선택"], .at(.edit, 3), .system(#selector(NSResponder.selectAll(_:))), keys: [.mac("⌘A")]),
        Command("edit.block", "블록 설정", "Extend Selection", ["블록 잡기", "범위 고르기"], .at(.edit, 3), .screen(.extendSelection), keys: [.hancom("F3")]),
        Command("edit.find", "찾기…", "Find", ["본문 찾기"], icon: .symbol("magnifyingglass"), .at(.edit, 4), .screen(.find), keys: [.mac("⌘F"), .hancom("⌃Q F")]),
        Command("edit.find.next", "다음 찾기", "Find Next", ["다시 찾기"], .at(.edit, 4), .screen(.findNext), keys: [.mac("⌘G"), .hancom("⌃L")]),
        Command("edit.find.previous", "이전 찾기", "Find Previous", ["거꾸로 찾기"], .at(.edit, 4), .screen(.findPrevious), keys: [.mac("⇧⌘G")]),
        Command("edit.replace", "찾아 바꾸기…", "Find and Replace", ["바꾸기", "모두 바꾸기"], icon: .symbol("arrow.left.arrow.right"), .at(.edit, 4), .dialog(.replace, engine: .replace), keys: [.mac("⌥⌘F"), .hancom("⌃Q A")]),
        Command("edit.go-to", "찾아가기…", "Go To", ["쪽으로 이동", "이동"], icon: .symbol("arrow.turn.down.right"), .at(.edit, 4), .dialog(.goTo, engine: nil), keys: [.hancom("⌥G")]),
    ]
}
