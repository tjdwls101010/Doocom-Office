import AppKit
import DesignSystem

extension CommandTable {
    static let edit: [Command] = [
        Command("edit.undo", "되돌리기", "Undo", ["실행 취소"], icon: .symbol("arrow.uturn.backward"), .at(.edit, 0), .system(#selector(PageView.undo(_:))), keys: [.mac("⌘Z"), .hancom("⌃Z")], needs: [.undo]),
        Command("edit.redo", "다시 실행", "Redo", ["실행 복귀", "다시 하기"], icon: .symbol("arrow.uturn.forward"), .at(.edit, 0), .system(#selector(PageView.redo(_:))), keys: [.mac("⇧⌘Z"), .hancom("⌃⇧Z")], needs: [.redo]),
        Command("edit.latest", "마지막 작업으로 이동", "Go to Latest Action", ["이후 작업", "기록", "최신 시점"], .at(.edit, 0), .screen(.goToLatest), needs: [.later]),
        Command("edit.cut", "오려 두기", "Cut", ["잘라내기"], icon: .symbol("scissors"), .at(.edit, 1), .system(#selector(NSText.cut(_:))), keys: [.mac("⌘X"), .hancom("⌃X"), .hancom("⇧⌦")], needs: [.selection]),
        Command("edit.copy", "복사하기", "Copy", [], icon: .symbol("doc.on.doc"), .at(.edit, 1), .system(#selector(NSText.copy(_:))), keys: [.mac("⌘C"), .hancom("⌃C")], needs: [.selection]),
        Command("edit.paste", "붙이기", "Paste", ["붙여넣기"], icon: .symbol("doc.on.clipboard"), .at(.edit, 1), .system(#selector(NSText.paste(_:))), keys: [.mac("⌘V"), .hancom("⇧Insert")]),
        Command("edit.paste.special", "골라 붙이기…", "Paste Special", ["붙이기 옵션", "서식 고르기"], .at(.edit, 1), .dialog(.pasteSpecial, engine: [.textPaste]), keys: [.hancom("⌃⌥V")]),
        Command("edit.paste.text", "글자만 붙이기", "Paste and Match Style", ["텍스트만", "서식 없이"], .at(.edit, 1), .system(#selector(NSTextView.pasteAsPlainText(_:))), keys: [.mac("⌥⇧⌘V")]),
        Command("edit.format.copy", "모양 복사", "Copy Formatting", ["서식 복사"], icon: .symbol("paintbrush"), .at(.edit, 2), .screen(.copyFormat), keys: [.mac("⌥⌘C")], needs: [.writing]),
        Command("edit.format.paste", "모양 붙이기", "Paste Formatting", ["서식 붙이기", "모양 입히기"], icon: .symbol("paintbrush.fill"), .at(.edit, 2), .screen(.pasteFormat), keys: [.mac("⌥⌘V")], needs: [.selection, .writing]),
        Command("edit.format.brush", "모양 복사하고 붙이기", "Copy or Paste Formatting", ["서식 복사", "붓", "모양 복사"], icon: .symbol("paintbrush"), .at(.edit, 2), .screen(.brushFormat), keys: [.hancom("⌥C")], needs: [.writing]),
        Command("edit.delete", "지우기", "Delete", ["삭제"], .at(.edit, 3), .system(#selector(NSText.delete(_:))), needs: [.selection]),
        Command("edit.delete.word", "한 단어 지우기", "Delete Word", ["뒤 단어 지우기"], .at(.edit, 3, "더 지우기"), .screen(.deleteWord(forward: true)), keys: [.hancom("⌃⌦"), .hancom("⌃T")]),
        Command("edit.delete.word-before", "앞 단어 지우기", "Delete Previous Word", [], .at(.edit, 3, "더 지우기"), .screen(.deleteWord(forward: false)), keys: [.hancom("⌃⌫")]),
        Command("edit.delete.line", "한 줄 지우기", "Delete Line", [], .at(.edit, 3, "더 지우기"), .screen(.deleteLine), keys: [.hancom("⌃Y")]),
        Command("edit.delete.line-rest", "줄 뒤 지우기", "Delete to End of Line", [], .at(.edit, 3, "더 지우기"), .screen(.deleteToLineEnd), keys: [.hancom("⌥Y")]),
        Command("edit.select-all", "모두 선택", "Select All", ["전체 선택"], .at(.edit, 4), .system(#selector(NSResponder.selectAll(_:))), keys: [.mac("⌘A")]),
        Command("edit.block", "블록 설정", "Extend Selection", ["블록 잡기", "낱말 블록", "문단 블록"], .at(.edit, 4), .screen(.extendSelection), keys: [.hancom("F3")]),
        Command("edit.find", "찾기…", "Find", ["본문 찾기", "탐색"], icon: .symbol("magnifyingglass"), .at(.edit, 5), .screen(.find), keys: [.mac("⌘F"), .hancom("⌃Q F")]),
        Command("edit.find.selection", "선택 부분으로 찾기", "Use Selection for Find", ["고른 글 찾기"], .at(.edit, 5), .screen(.findSelection), keys: [.mac("⌘E")], needs: [.selection]),
        Command("edit.find.next", "다음 찾기", "Find Next", ["다시 찾기"], .at(.edit, 5), .screen(.findNext), keys: [.mac("⌘G"), .hancom("⌃L")]),
        Command("edit.find.previous", "이전 찾기", "Find Previous", ["거꾸로 찾기"], .at(.edit, 5), .screen(.findPrevious), keys: [.mac("⇧⌘G"), .hancom("⌃Q L")]),
        Command("edit.replace", "찾아 바꾸기…", "Find and Replace", ["바꾸기", "모두 바꾸기"], icon: .symbol("arrow.left.arrow.right"), .at(.edit, 5), .screen(.replace), keys: [.mac("⌥⌘F"), .hancom("⌃Q A")]),
        Command("edit.replace.shape", "모양으로 찾아 바꾸기…", "Find and Replace Formatting", ["서식 찾기", "글자 모양 바꾸기", "글꼴 바꾸기"], .at(.edit, 5), .dialog(.replace, engine: [.textReplace])),
        Command("edit.go-to", "찾아가기…", "Go To", ["쪽으로 이동", "이동"], icon: .symbol("arrow.turn.down.right"), .at(.edit, 5), .dialog(.goTo, engine: []), keys: [.hancom("⌥G")]),
    ]
}
