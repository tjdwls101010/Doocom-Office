import AppKit
import DesignSystem

extension CommandTable {
    static let file: [Command] = [
        Command("file.new", "새 문서…", "New Document", ["새 글"], icon: .symbol("doc.badge.plus"), .at(.file, 0), .screen(.newDocument), keys: [.mac("⌘N"), .hancom("⌥N")]),
        Command("file.open", "열기…", "Open", ["불러오기"], icon: .symbol("folder"), .at(.file, 0), .system(#selector(NSDocumentController.openDocument(_:))), keys: [.mac("⌘O"), .hancom("⌥O")]),
        Command("file.close", "닫기", "Close", ["문서 닫기"], .at(.file, 1), .system(#selector(NSWindow.performClose(_:))), keys: [.mac("⌘W")]),
        Command("file.save", "저장", "Save", ["저장하기"], icon: .symbol("square.and.arrow.down"), .at(.file, 1), .system(#selector(NSDocument.save(_:))), keys: [.mac("⌘S"), .hancom("⌥S")]),
        Command("file.save-as", "다른 이름으로 저장…", "Save As", [], .at(.file, 1), .system(#selector(NSDocument.saveAs(_:))), keys: [.mac("⇧⌘S"), .hancom("⌥V")]),
        Command("file.pdf", "PDF로 내보내기…", "Export as PDF", ["PDF로 저장하기"], icon: .symbol("square.and.arrow.up"), .at(.file, 2), .screen(.exportPDF)),
        Command("file.password", "문서 암호…", "Document Password", ["암호 설정", "암호 해제", "문서 암호 바꾸기", "보안"], icon: .symbol("lock"), .at(.file, 3), .dialog(.password, engine: nil)),
        Command("file.information", "문서 정보…", "Document Properties", ["제목", "지은이", "글자 수", "통계"], icon: .symbol("info.circle"), .at(.file, 3), .dialog(.information, engine: nil), keys: [.hancom("⌃Q I")]),
        Command("file.print", "인쇄…", "Print", ["프린트", "출력"], icon: .symbol("printer"), .at(.file, 4), .screen(.print), keys: [.mac("⌘P"), .hancom("⌥P")]),
    ]
}
