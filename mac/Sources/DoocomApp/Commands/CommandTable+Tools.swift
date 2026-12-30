import AppKit
import DesignSystem
import DoocomKit

extension CommandTable {
    static let tools: [Command] = [
        Command("tools.spelling.next", "다음 맞춤법 오류", "Next Misspelling", ["맞춤법 검사", "교정"], icon: .symbol("text.badge.checkmark"), .at(.tools, 0), .screen(.nextMisspelling), keys: [.mac("⌘;"), .hancom("F8")]),
        Command("tools.spelling.suggest", "추천 단어 보기", "Show Suggestions", ["맞춤법 고치기", "교정", "맞춤법 추천", "추천 말 보기"], .at(.tools, 0), .screen(.suggestSpelling), keys: [.mac("⇧⌘;")]),
        Command("tools.spelling", "맞춤법 밑줄 보이기", "Check Spelling While Typing", ["맞춤법 도우미", "빨간 줄"], icon: .symbol("underline"), .at(.tools, 0), .screen(.toggleSpelling), check: { $0.spelling ? .on : .off }),
        Command("tools.missing-fonts", "대체 글꼴 보기", "Show Substituted Fonts", ["없는 글꼴", "글꼴 바뀜", "글꼴 설치"], .at(.tools, 1), .screen(.showMissingFonts), needs: [.missingFonts]),
        Command("tools.compare.saved", "저장 시점과 비교", "Compare with Last Saved", ["바뀐 곳 보기", "변경 내용", "고친 곳 찾기", "버전 비교"], icon: .symbol("plus.forwardslash.minus"), .at(.tools, 2), .screen(.compareSaved), needs: [.file]),
        Command("tools.compare.file", "다른 문서와 비교…", "Compare with Another Document", ["문서 비교", "버전 비교", "바뀐 곳 찾기", "두 문서 비교"], .at(.tools, 2), .screen(.compareFile)),
        Command("tools.compare.next", "다음 바뀐 곳", "Next Difference", ["비교", "고친 곳", "확인할 곳"], .at(.tools, 2), .screen(.nextDifference(1)), needs: [.changes]),
        Command("tools.compare.previous", "이전 바뀐 곳", "Previous Difference", ["비교", "고친 곳", "확인할 곳"], .at(.tools, 2), .screen(.nextDifference(-1)), needs: [.changes]),
        Command("tools.compare.end", "비교 끝내기", "Stop Comparing", ["비교 닫기"], .at(.tools, 2), .screen(.endComparing), needs: [.comparing]),
    ]

    /// 앱·윈도우·도움말 메뉴. 이름은 macOS가 모든 앱에서 쓰는 말이다.
    static let application: [Command] = [
        Command("app.about", "\(Brand.current.name)에 관하여", "About", ["버전", "정보"], .at(.app, 0), .screen(.about)),
        Command("app.update", "업데이트 확인…", "Check for Updates", ["새 버전", "새 판", "버전 올리기", "최신 버전"], .at(.app, 0), .screen(.update), needs: [.updates]),
        Command("app.settings", "설정…", "Settings", ["환경 설정", "단축키 바꾸기", "외관", "리퀴드", "솔리드", "투명도", "강조 색", "앱 아이콘"], icon: .symbol("gearshape"), .at(.app, 1), .screen(.settings), keys: [.mac("⌘,")]),
        Command("app.hide", "\(Brand.current.name) 가리기", "Hide", [], .at(.app, 2), .system(#selector(NSApplication.hide(_:))), keys: [.mac("⌘H")]),
        Command("app.hide-others", "기타 가리기", "Hide Others", [], .at(.app, 2), .system(#selector(NSApplication.hideOtherApplications(_:))), keys: [.mac("⌥⌘H")]),
        Command("app.show-all", "모두 보기", "Show All", [], .at(.app, 2), .system(#selector(NSApplication.unhideAllApplications(_:)))),
        Command("app.quit", "\(Brand.current.name) 종료", "Quit", ["끝내기"], .at(.app, 3), .system(#selector(NSApplication.terminate(_:))), keys: [.mac("⌘Q"), .hancom("⌥X")]),
        Command("window.minimize", "최소화", "Minimize", [], .at(.window, 0), .system(#selector(NSWindow.performMiniaturize(_:))), keys: [.mac("⌘M")]),
        Command("window.zoom", "확대/축소", "Zoom Window", [], .at(.window, 0), .system(#selector(NSWindow.performZoom(_:)))),
        Command("window.tab.previous", "이전 탭 보기", "Show Previous Tab", ["이전 문서", "탭 바꾸기"], .at(.window, 1), .screen(.stepTab(-1)), keys: [.mac("⌃⇧⇥")], needs: [.tabs]),
        Command("window.tab.next", "다음 탭 보기", "Show Next Tab", ["다음 문서", "탭 바꾸기"], .at(.window, 1), .screen(.stepTab(1)), keys: [.mac("⌃⇥")], needs: [.tabs]),
        Command("window.tab.detach", "새로운 윈도우로 탭 이동", "Move Tab to New Window", ["탭 떼기", "창 나누기", "새 창으로"], .at(.window, 1), .screen(.detachTab), needs: [.tabs]),
        Command("window.merge", "모든 윈도우 통합", "Merge All Windows", ["창 합치기", "탭으로 모으기"], .at(.window, 1), .screen(.mergeWindows), needs: [.windows]),
        Command("window.front", "모두 앞으로 가져오기", "Bring All to Front", [], .at(.window, 2), .system(#selector(NSApplication.arrangeInFront(_:)))),
        Command("help.shortcuts", "단축키와 도움말", "Keyboard Shortcuts", ["도움말", "단축 글쇠", "단축키 표"], icon: .symbol("keyboard"), .at(.help, 0), .screen(.shortcutHelp), keys: [.hancom("F1")]),
        Command("help.website", "프로젝트 웹사이트", "Project Website", ["깃허브", "문제 알리기", "프로젝트 누리집"], .at(.help, 0), .screen(.website)),
    ]
}
