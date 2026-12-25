import AppKit

/// 뷰 하나에 직접 그린 여러 칸(탭, 스타일, 문자표)을 화면을 읽는 프로그램에 하나씩 내준다.
///
/// 읽는 프로그램은 목록을 받아 두었다가 나중에 하나씩 묻는데, AppKit은 조각을 붙잡아 두지 않는다. 물을 때마다 새로 만들면 묻기 전에 사라지므로 여기서 갖고 있고, 다시 물으면 같은 조각의 내용만 고친다.
@MainActor
public final class SpokenParts {
    public struct Part {
        let name: String
        let role: NSAccessibility.Role
        let subrole: NSAccessibility.Subrole?
        let isChosen: Bool
        /// 뷰의 좌표로 적은 자리
        let frame: CGRect
        /// 누를 수 없는 까닭
        let unavailable: String?
        let press: @MainActor () -> Void

        public init(_ name: String, _ role: NSAccessibility.Role, _ subrole: NSAccessibility.Subrole? = nil, isChosen: Bool, frame: CGRect, unavailable: String? = nil, press: @escaping @MainActor () -> Void) {
            (self.name, self.role, self.subrole, self.isChosen) = (name, role, subrole, isChosen)
            (self.frame, self.unavailable, self.press) = (frame, unavailable, press)
        }
    }

    private final class Element: NSAccessibilityElement {
        var press: (@MainActor () -> Void)?
        override func accessibilityPerformPress() -> Bool {
            guard let press else { return false }
            MainActor.assumeIsolated { press() }
            return true
        }
    }

    private var elements: [Element] = []

    public init() {}

    public func elements(of view: NSView, _ parts: [Part]) -> [Any] {
        while elements.count < parts.count { elements.append(Element()) }
        elements.removeLast(elements.count - parts.count)
        for (element, part) in zip(elements, parts) {
            element.setAccessibilityParent(view)
            element.setAccessibilityRole(part.role)
            element.setAccessibilitySubrole(part.subrole)
            element.setAccessibilityLabel(part.name)
            element.setAccessibilityValue(part.isChosen)
            element.setAccessibilitySelected(part.isChosen)
            element.setAccessibilityEnabled(part.unavailable == nil)
            element.setAccessibilityHelp(part.unavailable)
            let flipped = CGRect(x: part.frame.minX, y: view.bounds.height - part.frame.maxY, width: part.frame.width, height: part.frame.height)
            element.setAccessibilityFrameInParentSpace(view.isFlipped ? flipped : part.frame)
            element.press = part.unavailable == nil ? part.press : nil
        }
        return elements
    }
}
