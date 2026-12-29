import AppKit
import DesignSystem

extension CommandTable {
    static let file: [Command] = [
        Command("file.new", "새 문서", "New Document", ["새 글"], icon: .symbol("doc.badge.plus"), .at(.file, 0), .system(#selector(NSDocumentController.newDocument(_:))), keys: [.mac("⌘N"), .hancom("⌥N")]),
        Command("file.template", "템플릿에서 새로 만들기…", "New from Template", ["서식", "양식", "견본", "문서마당", "보고서", "계획서", "업무보고", "공문", "회의록"], icon: .symbol("doc.text"), .at(.file, 0), .screen(.templates), keys: [.mac("⇧⌘N")]),
        Command("file.start", "첫 화면…", "Start Screen", ["문서마당", "서식", "최근 문서"], icon: .symbol("square.grid.2x2"), .at(.file, 0), .screen(.start), keys: [.hancom("⌃⌥N")]),
        Command("file.open", "열기…", "Open", ["불러오기"], icon: .symbol("folder"), .at(.file, 0), .system(#selector(NSDocumentController.openDocument(_:))), keys: [.mac("⌘O"), .hancom("⌥O")]),
        Command("file.close", "닫기", "Close", ["문서 닫기"], .at(.file, 1), .system(#selector(NSWindow.performClose(_:))), keys: [.mac("⌘W")]),
        Command("file.close.others", "다른 탭 닫기", "Close Other Tabs", ["다른 문서 닫기"], .at(.file, 1), .screen(.closeOtherTabs), needs: [.tabs]),
        Command("file.close.window", "윈도우 닫기", "Close Window", ["창 닫기", "탭 모두 닫기"], .at(.file, 1), .screen(.closeWindow), keys: [.mac("⇧⌘W")]),
        Command("file.save", "저장", "Save", ["저장하기"], icon: .symbol("square.and.arrow.down"), .at(.file, 1), .system(#selector(NSDocument.save(_:))), keys: [.mac("⌘S"), .hancom("⌥S"), .hancom("⌃S")]),
        Command("file.save-as", "다른 이름으로 저장…", "Save As", ["형식 바꾸기", "hwp로 저장", "hwpx로 저장"], .at(.file, 1), .system(#selector(NSDocument.saveAs(_:))), keys: [.mac("⇧⌘S"), .hancom("⌥V")]),
        Command("file.duplicate", "복제", "Duplicate", ["사본 만들기"], icon: .symbol("plus.square.on.square"), .at(.file, 1), .system(#selector(NSDocument.duplicate(_:)))),
        Command("file.rename", "이름 변경…", "Rename", ["파일 이름 바꾸기"], icon: .symbol("pencil"), .at(.file, 1), .system(#selector(NSDocument.rename(_:))), needs: [.file]),
        Command("file.move", "다음으로 이동…", "Move To", ["다른 폴더로 옮기기"], icon: .symbol("folder"), .at(.file, 1), .system(#selector(NSDocument.move(_:))), needs: [.file]),
        Command("file.revert", "저장 시점으로 복귀", "Revert to Saved", ["고친 것 버리기", "마지막 저장으로 되돌리기"], icon: .symbol("arrow.counterclockwise"), .at(.file, 1), .system(#selector(NSDocument.revertToSaved(_:))), needs: [.file, .edited]),
        Command("file.share", "공유…", "Share", ["보내기", "메일로 보내기", "AirDrop", "에어드롭", "메시지로 보내기"], icon: .symbol("square.and.arrow.up"), .at(.file, 2), .screen(.share)),
        Command("file.pdf", "PDF로 내보내기…", "Export as PDF", ["PDF로 저장하기"], icon: .symbol("doc.richtext"), .at(.file, 2, "내보내기"), .screen(.exportPDF)),
        Command("file.png", "PNG로 내보내기…", "Export as PNG", ["그림으로 저장하기", "이미지로 내보내기"], icon: .symbol("photo.on.rectangle"), .at(.file, 2, "내보내기"), .screen(.exportPNG)),
        Command("file.text", "텍스트로 내보내기…", "Export as Plain Text", ["txt", "글만"], icon: .symbol("doc.plaintext"), .at(.file, 2, "내보내기"), .screen(.exportText(markdown: false))),
        Command("file.markdown", "Markdown으로 내보내기…", "Export as Markdown", ["마크다운", "md"], icon: .symbol("number"), .at(.file, 2, "내보내기"), .screen(.exportText(markdown: true))),
        Command("file.pictures", "문서에 든 그림 모두 저장…", "Save All Pictures", ["그림 꺼내기", "그림 추출", "원본 그림", "사진 저장", "그림 저장", "그림 파일", "그림 내보내기", "이미지 저장", "이미지 추출", "이미지 내보내기", "사진 내보내기"], icon: .symbol("photo.stack"), .at(.file, 2, "내보내기"), .screen(.saveAllPictures)),
        Command("file.password", "문서 암호…", "Document Password", ["암호 설정", "암호 해제", "문서 암호 바꾸기", "보안", "비밀번호", "패스워드"], icon: .symbol("lock"), .at(.file, 3), .dialog(.password, engine: [])),
        Command("file.information", "문서 정보…", "Document Properties", ["제목", "지은이", "글자 수", "통계"], icon: .symbol("info.circle"), .at(.file, 3), .dialog(.information, engine: [.information]), keys: [.hancom("⌃Q I"), .hancom("⌃Q D")]),
        Command("file.print", "인쇄…", "Print", ["프린트", "출력"], icon: .symbol("printer"), .at(.file, 4), .screen(.print), keys: [.mac("⌘P"), .hancom("⌥P")]),
    ]
}
