import AppKit

/// 창틀의 모습. 고른 것, 시스템의 설정, macOS의 판을 합쳐 여기서만 정한다. 화면을 그리는 코드는 어느 모습인지 묻지 않고 `Palette`의 색을 쓴다.
public struct Look: Equatable, Sendable {
    public enum Style: String, CaseIterable, Sendable { case solid, liquid }

    /// 사람이 고른 것. 쓸 수 없는 때에도 지우지 않는다.
    public struct Choice: Equatable, Sendable {
        public var style: Style
        /// 유리 위에 덮는 창틀 색의 진하기. 0이면 바탕화면이 가장 잘 비친다.
        public var cover: CGFloat
        public init(_ style: Style, cover: CGFloat = Look.usualCover) { (self.style, self.cover) = (style, min(max(cover, 0), Look.mostCover)) }
    }

    public static let usualCover: CGFloat = 0.30
    public static let mostCover: CGFloat = 0.85

    /// 리퀴드를 골랐는데 솔리드로 보이는 까닭
    public enum Obstacle: Sendable {
        case oldSystem, reducedTransparency, increasedContrast

        public var told: String {
            switch self {
            case .oldSystem: "리퀴드는 macOS 26부터 사용할 수 있습니다."
            case .reducedTransparency: "시스템 설정의 ‘투명도 줄이기’가 켜져 있어 솔리드로 보입니다."
            case .increasedContrast: "시스템 설정의 ‘대비 증가’가 켜져 있어 솔리드로 보입니다."
            }
        }
    }

    /// 덮는 색의 진하기. 솔리드면 없다.
    public let cover: CGFloat?

    public static func decide(_ choice: Choice, _ obstacle: Obstacle?) -> Look { Look(cover: choice.style == .liquid && obstacle == nil ? choice.cover : nil) }

    // MARK: 지금

    /// 색을 풀 때마다 읽는다. 주 스레드에서만 바꾼다.
    nonisolated(unsafe) public private(set) static var now = Look(cover: nil)

    /// 아직 고르지 않은 사람이 보는 것. 리퀴드를 쓸 수 없는 macOS에서는 고를 수도 없으므로 솔리드다.
    @MainActor public static var usual: Choice { Choice(obstacle() == .oldSystem ? .solid : .liquid) }

    @MainActor private static var choice = usual

    /// 시험은 이 Mac의 설정 대신 이것을 바꾼다.
    @MainActor public static var obstacle: () -> Obstacle? = {
        guard #available(macOS 26, *) else { return .oldSystem }
        let system = NSWorkspace.shared
        return system.accessibilityDisplayShouldReduceTransparency ? .reducedTransparency : system.accessibilityDisplayShouldIncreaseContrast ? .increasedContrast : nil
    }

    /// 고른 것이나 시스템의 설정이 바뀌었을 때 부른다. 열린 창이 모두 바로 따른다.
    @MainActor
    public static func wear(_ new: Choice? = nil) {
        if let new { choice = new }
        let (old, next) = (now, decide(choice, obstacle()))
        guard next != old else { return }
        now = next
        for window in NSApplication.shared.windows {
            guard let content = window.contentView else { continue }
            Backdrop.dress(window)
            // 막대를 움직이는 동안에는 덮는 색만 달라진다.
            if (old.cover == nil) != (next.cover == nil) { repaint(content.superview ?? content) }
        }
    }

    /// 색이 모두 달라졌다.
    @MainActor
    private static func repaint(_ view: NSView) {
        view.needsDisplay = true
        view.subviews.forEach(repaint)
    }
}
