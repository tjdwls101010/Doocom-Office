import AppKit

/// 창이 없어도 할 수 있는 일을 맡는 쪽
@MainActor
protocol AppActions: AnyObject {
    func act(_ action: ScreenAction)
}

extension NSApplication {
    /// 앱 대리자. 시험에는 없다.
    var actions: AppActions? { delegate as? AppActions }
}
