import AppKit

extension NSButton {
    /// 펼치는 칸은 누르는 순간 열린다. 그래야 누른 채 끌어 메뉴에서 고르고 놓을 수 있다. 시스템의 팝업 단추가 이렇게 한다.
    func openOnPress() {
        guard isEnabled else { return }
        isHighlighted = true
        needsDisplay = true
        sendAction(action, to: target)
        isHighlighted = false
        needsDisplay = true
    }
}

/// 시스템 설정의 '키보드 탐색'. 켜져 있으면 Tab이 글 칸만이 아니라 단추에도 간다.
@MainActor
public enum KeyboardNavigation {
    /// 시험은 이것을 바꾼다. 보통은 시스템의 설정이다.
    public static var isOn: () -> Bool = { NSApplication.shared.isFullKeyboardAccessEnabled }

    /// 평소에는 초점을 받지 않는 단추가 지금은 받는가. 마우스로 누를 때는 설정과 상관없이 본문의 초점을 빼앗지 않는다.
    public static var reachesButtons: Bool { isOn() && NSApplication.shared.currentEvent?.type != .leftMouseDown }
}
