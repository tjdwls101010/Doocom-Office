import AppKit

/// 강조색 한 벌. 켜진 것, 고른 것, 기본 단추에만 쓴다.
///
/// 시스템 설정의 강조색이 '여러 색'이면 앱의 파랑, 고른 색이 있으면 그 색이다. 쓰지 않는 창에서는 회색으로 물러난다.
public struct Accents: Sendable {
    /// 면과 테두리
    public let fill: NSColor
    /// 바탕 위의 글자와 그림. 고른 색 그대로면 읽히지 않는 것이 있어(노랑) 밝기만 옮긴다.
    public let ink: NSColor
    /// 칸의 색 위의 글자
    public let inkOnField: NSColor
    /// `fill` 위의 글자
    public let on: NSColor
    /// 켜진 단추와 고른 줄의 옅은 면
    public let soft: NSColor

    /// 쓰고 있는 창의 것
    public static let active = Accents(fill: Palette.accent, ink: Palette.accentInk, inkOnField: Palette.accentInkOnField, on: Palette.onAccent, soft: Palette.accentSoft)
    /// 뒤에 있는 창의 것. 켜졌다는 것은 남고 눈길은 끌지 않는다.
    public static let resting = Accents(fill: Palette.restingFill, ink: Palette.text, inkOnField: Palette.text, on: Palette.restingOn, soft: Palette.pressed)
}

/// 강조색으로 그리는 뷰. 창을 오가거나 시스템의 색과 대비를 바꾸면 다시 그린다.
@MainActor
public protocol ShowsAccent: NSView {}

@MainActor
public enum Activity {
    /// 이 창을 쓰고 있는가. 모양 창이나 색 창이 앞에 떠 있어도 고치고 있는 문서의 창은 쓰는 창이다. 시험의 창은 화면에 없어 늘 쓰지 않는 것이 되므로, 시험은 이것을 바꾼다.
    public static var isActive: (NSWindow?) -> Bool = { window in
        guard let window else { return false }
        return window.isKeyWindow || window.isMainWindow || window.attachedSheet?.isKeyWindow == true || window.parent.map { $0.isMainWindow } == true
    }

    /// 켜짐을 색만으로 말하지 않는가. 시스템의 '색상 없이 구별'이나 '대비 증가'를 켰을 때다.
    public static var marksEdges: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldDifferentiateWithoutColor || NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast }

    /// 앱이 켜질 때 한 번 부른다.
    public static func watch() {
        let redraw: @Sendable (Notification) -> Void = { note in
            let window = note.object as? NSWindow
            MainActor.assumeIsolated {
                Look.wear()
                (window.map(family) ?? NSApplication.shared.windows).forEach { refresh($0.contentView?.superview) }
            }
        }
        for name in [NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification, NSWindow.didBecomeMainNotification, NSWindow.didResignMainNotification, NSColor.systemColorsDidChangeNotification] {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main, using: redraw)
        }
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil, queue: .main, using: redraw)
    }

    /// 함께 물러나고 돌아오는 창들. 옆에 띄운 모양 창과 시트에는 문서 창을 오간 알림이 오지 않는다.
    static func family(_ window: NSWindow) -> [NSWindow] { [window] + (window.childWindows ?? []) + [window.attachedSheet, window.sheetParent, window.parent].compactMap { $0 } }

    static func refresh(_ view: NSView?) {
        guard let view else { return }
        if view is ShowsAccent { view.needsDisplay = true }
        view.subviews.forEach(refresh)
    }
}

extension NSView {
    /// 이 뷰가 있는 창에 맞는 강조색
    public var accents: Accents { Activity.isActive(window) ? .active : .resting }

    /// 켜진 것의 둘레에 긋는 선. 옅은 면만으로는 바탕과 구별하기 어려운 사람에게만 보인다.
    public func markEdge(_ shape: NSBezierPath) {
        guard Activity.marksEdges() else { return }
        accents.ink.setStroke()
        shape.lineWidth = 1
        shape.stroke()
    }
}

/// 두 색의 대비(WCAG)
public enum Contrast {
    static func luminance(_ color: NSColor) -> CGFloat {
        guard let own = color.usingColorSpace(.sRGB) else { return 0 }
        let linear = { (value: CGFloat) in value <= 0.04045 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4) }
        return 0.2126 * linear(own.redComponent) + 0.7152 * linear(own.greenComponent) + 0.0722 * linear(own.blueComponent)
    }

    public static func ratio(_ one: NSColor, _ other: NSColor) -> CGFloat {
        let (a, b) = (luminance(one), luminance(other))
        return (max(a, b) + 0.05) / (min(a, b) + 0.05)
    }

    /// 비치는 색을 바탕에 얹은 결과
    public static func over(_ color: NSColor, _ back: NSColor) -> NSColor {
        guard let own = color.usingColorSpace(.sRGB), let back = back.usingColorSpace(.sRGB) else { return color }
        let mix = { (a: CGFloat, b: CGFloat) in a * own.alphaComponent + b * (1 - own.alphaComponent) }
        return NSColor(srgbRed: mix(own.redComponent, back.redComponent), green: mix(own.greenComponent, back.greenComponent), blue: mix(own.blueComponent, back.blueComponent), alpha: 1)
    }

    /// 모든 바탕에서 대비가 `least` 이상이 될 때까지 `toward`(검정이나 흰색) 쪽으로 옮긴다. 색상은 남는다.
    public static func legible(_ color: NSColor, on backs: [NSColor], toward end: NSColor, least: CGFloat = 4.5) -> NSColor {
        for step in 0...20 {
            guard let own = color.usingColorSpace(.sRGB)?.blended(withFraction: CGFloat(step) / 20, of: end) else { break }
            if backs.allSatisfy({ ratio(own, $0) >= least }) { return own }
        }
        return end
    }
}
