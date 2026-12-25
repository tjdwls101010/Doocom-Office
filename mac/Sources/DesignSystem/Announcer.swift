import AppKit

/// 화면을 읽어 주는 기능에 알릴 말. 초점이 움직이지 않은 채 바뀐 것(고른 줄, 찾은 수, 실패의 까닭)은 말하지 않으면 전해지지 않는다. 앱에서 알리는 길은 이 하나다.
@MainActor
public enum Announcer {
    /// 시험은 이것을 바꿔 무엇을 말했는지 본다. 읽어 주는 기능이 꺼져 있으면 말을 만들지도 않는다.
    public static var isListening: () -> Bool = { NSWorkspace.shared.isVoiceOverEnabled }
    public static var post: (String, NSView) -> Void = { text, view in
        NSAccessibility.post(element: view.window ?? view, notification: .announcementRequested, userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue])
    }

    public static func say(_ text: @autoclosure () -> String?, from view: NSView) {
        guard isListening(), let text = text(), !text.isEmpty else { return }
        post(text, view)
    }
}
