import AppKit
import DesignSystem

extension CommandTable {
    static let view: [Command] = [
        Command("view.palette", "모든 기능 검색", "Command Palette", ["기능 찾기", "명령 검색", "도우미"], icon: .symbol("magnifyingglass"), .at(.view, 0), .screen(.commandPalette), keys: [.mac("⌘K")]),
        Command("view.ribbon", "리본 구성", "Ribbon Layout", ["도구 상자", "화면 구성"], icon: .symbol("macwindow"), .at(.view, 1), .screen(.setLayout(.ribbon)), check: { $0.view.layout == .ribbon ? .on : .off }),
        Command("view.compact", "간결 구성", "Compact Layout", ["화면 구성"], icon: .symbol("rectangle.righthalf.inset.filled"), .at(.view, 1), .screen(.setLayout(.compact)), check: { $0.view.layout == .compact ? .on : .off }),
        Command("view.ribbon.open", "리본 펼치기", "Show Ribbon", ["도구 상자 접기", "리본 접기"], icon: .symbol("chevron.up"), .at(.view, 2), .screen(.toggleRibbon), keys: [.mac("⌥⌘R")], check: { $0.view.ribbonOpen ? .on : .off }),
        Command("view.sidebar", "사이드바", "Sidebar", ["작업 창"], icon: .symbol("sidebar.left"), .at(.view, 2), .screen(.toggleSidebar), keys: [.mac("⌃⌘S")], check: { $0.panels.sidebar ? .on : .off }),
        Command("view.outline", "개요", "Outline", ["개요 보기", "제목 목록", "문서 구조"], icon: .symbol("list.bullet.indent"), .at(.view, 2), .screen(.showPane(.outline)), check: { $0.panels.sidebar && $0.pane == .outline ? .on : .off }),
        Command("view.pages", "쪽", "Page Thumbnails", ["쪽 모양 보기", "축소판", "쪽 목록"], icon: .symbol("sidebar.squares.left"), .at(.view, 2), .screen(.showPane(.pages)), check: { $0.panels.sidebar && $0.pane == .pages ? .on : .off }),
        Command("view.history", "기록", "History", ["작업 기록", "작업 내역", "히스토리", "되돌리기 목록"], icon: .symbol("arrow.counterclockwise"), .at(.view, 2), .screen(.showPane(.history)), check: { $0.panels.sidebar && $0.pane == .history ? .on : .off }),
        Command("view.inspector", "속성 패널", "Inspector", ["서식 패널", "작업 창"], icon: .symbol("sidebar.right"), .at(.view, 2), .screen(.toggleInspector), keys: [.mac("⌥⌘I")], check: { $0.panels.inspector ? .on : .off }),
        Command("view.assist", "두컴 AI", "Doocom AI", ["인공지능", "AI에게 요청", "챗봇", "Claude", "GPT", "Codex", "Gemini", "요약", "다듬기"], icon: .symbol("text.bubble"), .at(.view, 2), .screen(.toggleAssist), keys: [.mac("⌥⌘A")], check: { $0.panels.assist ? .on : .off }),
        Command("view.focus.next", "다음 영역으로 이동", "Focus Next Area", ["사이드바로 초점", "속성 패널로 초점", "초점 옮기기"], .at(.view, 2), .screen(.moveFocus(1)), keys: [.mac("⌃⌘]")]),
        Command("view.focus.previous", "이전 영역으로 이동", "Focus Previous Area", ["초점 옮기기"], .at(.view, 2), .screen(.moveFocus(-1)), keys: [.mac("⌃⌘[")]),
        Command("view.ruler", "눈금자", "Ruler", ["가로 눈금자"], icon: .symbol("ruler"), .at(.view, 2), .screen(.toggleRuler), check: { $0.view.ruler ? .on : .off }),
        Command("view.line-numbers", "줄 번호", "Line Numbers", ["줄 번호 보이기", "행 번호", "줄 세기"], icon: .symbol("list.number"), .at(.view, 2), .screen(.toggleLineNumbers), check: { $0.view.lineNumbers ? .on : .off }),
        Command("view.marks", "조판 부호 보이기", "Show Invisibles", ["문단 부호", "숨은 문자", "빈칸 보기", "쪽 나눔 보기"], icon: .symbol("paragraphsign"), .at(.view, 2), .screen(.toggleMarks), keys: [.mac("⇧⌘I"), .hancom("⌃G C")], check: { $0.view.marks ? .on : .off }),
        Command("view.bare-lines", "투명 선 보이기", "Show Invisible Borders", ["테두리 없는 표", "칸 경계 보기"], icon: .symbol("squareshape.dashed.squareshape"), .at(.view, 2), .screen(.toggleBareLines), keys: [.hancom("⌃G T")], check: { $0.view.bareLines ? .on : .off }),
        Command("view.zoom.in", "확대", "Zoom In", ["크게 보기"], icon: .symbol("plus.magnifyingglass"), .at(.view, 3), .screen(.zoomIn), keys: [.mac("⌘="), .hancom("⇧Num+")]),
        Command("view.zoom.out", "축소", "Zoom Out", ["작게 보기"], icon: .symbol("minus.magnifyingglass"), .at(.view, 3), .screen(.zoomOut), keys: [.mac("⌘-"), .hancom("⇧Num-")]),
        Command("view.zoom.actual", "실제 크기", "Actual Size", ["100%", "1:1"], icon: .actualSize, .at(.view, 3), .screen(.zoomActual), keys: [.mac("⌘0"), .hancom("⌃G Q")], check: { !$0.view.allPages && $0.fit == .none && abs($0.zoom - 1) < 0.0005 ? .on : .off }),
        Command("view.zoom.width", "폭 맞춤", "Fit Width", ["폭에 맞추기"], icon: .symbol("arrow.left.and.right"), .at(.view, 3), .screen(.zoomWidth), keys: [.mac("⌘9"), .hancom("⌃G W")], check: { $0.fit == .width ? .on : .off }),
        Command("view.zoom.page", "쪽 맞춤", "Fit Page", ["쪽에 맞추기", "쪽 전체 보기"], icon: .fitPage, .at(.view, 3), .screen(.zoomPage), keys: [.mac("⌘8"), .hancom("⌃G P")], check: { $0.fit == .page ? .on : .off }),
        Command("view.pages.one", "한 쪽", "Single Page", ["한 쪽 보기", "한 쪽씩 늘어놓기"], icon: .onePage, .at(.view, 4), .screen(.setSpread(false)), check: { !$0.view.allPages && !$0.view.spread ? .on : .off }),
        Command("view.pages.two", "두 쪽", "Two Pages", ["두 쪽 보기", "두 쪽 나란히", "맞쪽 보기", "펼쳐 보기"], icon: .twoPages, .at(.view, 4), .screen(.setSpread(true)), check: { !$0.view.allPages && $0.view.spread ? .on : .off }),
        Command("view.pages.scroll", "연속 스크롤", "Continuous Scroll", ["한 쪽씩 넘겨 보기", "쪽 넘기기", "이어서 보기"], icon: .flowingPages, .at(.view, 4), .screen(.togglePaged), check: { $0.view.allPages || $0.view.paged ? .off : .on }),
        Command("view.pages.all", "모든 쪽 보기", "All Pages", ["여러 쪽 보기", "쪽 모아 보기", "한눈에 보기", "축소판"], icon: .symbol("square.grid.3x2"), .at(.view, 5), .screen(.allPages), keys: [.mac("⌥⌘6")], check: { $0.view.allPages ? .on : .off }),
        Command("view.full-screen", "전체 화면", "Full Screen", [], .at(.view, 5), .system(#selector(NSWindow.toggleFullScreen(_:))), keys: [.mac("⌃⌘F"), .hancom("⌃G Z")]),
    ]
}
