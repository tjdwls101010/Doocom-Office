import AppKit

/// 색. 밝음과 어둠의 짝을 여기서만 정한다.
public enum Palette {
    /// 켜진 상태, 고른 것, 기본 단추에만 쓰는 하나뿐인 강조색
    public static let accent = pair(rgb(0.16, 0.42, 0.86), rgb(0.40, 0.62, 1.0))
    /// 강조색 바탕 위의 글자
    public static let onAccent = pair(.white, rgb(0.06, 0.09, 0.16))
    public static let accentSoft = pair(rgb(0.16, 0.42, 0.86, 0.12), rgb(0.40, 0.62, 1.0, 0.22))

    /// 리본·상태줄·사이드바의 바탕
    public static let chrome = pair(rgb(0.973, 0.975, 0.980), rgb(0.145, 0.149, 0.160))
    /// 대화상자와 떠 있는 판의 바탕
    public static let panel = pair(rgb(0.985, 0.986, 0.990), rgb(0.165, 0.169, 0.180))
    /// 글을 넣거나 고르는 칸의 바탕
    public static let field = pair(.white, rgb(0.215, 0.220, 0.235))
    /// 종이가 놓이는 책상
    public static let desk = pair(rgb(0.905, 0.910, 0.920), rgb(0.090, 0.092, 0.100))

    public static let hairline = pair(rgb(0, 0, 0, 0.10), rgb(1, 1, 1, 0.12), contrast: 3)
    public static let fieldBorder = pair(rgb(0, 0, 0, 0.17), rgb(1, 1, 1, 0.17), contrast: 3)
    public static let hover = pair(rgb(0, 0, 0, 0.055), rgb(1, 1, 1, 0.09))
    public static let pressed = pair(rgb(0, 0, 0, 0.11), rgb(1, 1, 1, 0.16))

    /// 글자색 셋은 `chrome` 위에서 대비 4.5 이상이다. 꺼진 것만 예외다.
    public static let text = pair(rgb(0.11, 0.12, 0.14), rgb(0.93, 0.935, 0.95))
    public static let secondaryText = pair(rgb(0.36, 0.38, 0.42), rgb(0.70, 0.715, 0.75))
    /// 꺼진 글과 안내하는 글은 비치지 않는 색이다. `NSTextField`는 초점이 없을 때 글을 겹쳐 그려, 비치는 색이면 초점이 있을 때보다 진해진다.
    public static let disabledText = pair(rgb(0.715, 0.718, 0.724), rgb(0.42, 0.425, 0.44))
    public static let placeholder = pair(rgb(0.59, 0.595, 0.605), rgb(0.545, 0.55, 0.565))
    public static let danger = pair(rgb(0.78, 0.16, 0.14), rgb(1.0, 0.50, 0.46))

    private static func rgb(_ red: CGFloat, _ green: CGFloat, _ blue: CGFloat, _ alpha: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: red, green: green, blue: blue, alpha: alpha)
    }

    /// `contrast`는 시스템의 "대비 증가"를 켰을 때 선을 몇 배 진하게 할지다.
    private static func pair(_ light: NSColor, _ dark: NSColor, contrast: CGFloat = 1) -> NSColor {
        NSColor(name: nil) { appearance in
            let names: [NSAppearance.Name] = [.aqua, .darkAqua, .accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua]
            let match = appearance.bestMatch(from: names) ?? .aqua
            let color = match == .darkAqua || match == .accessibilityHighContrastDarkAqua ? dark : light
            let raised = match == .accessibilityHighContrastAqua || match == .accessibilityHighContrastDarkAqua
            return raised && contrast > 1 ? color.withAlphaComponent(min(1, color.alphaComponent * contrast)) : color
        }
    }
}

/// 간격은 4pt의 배수다.
public enum Space {
    public static let tiny: CGFloat = 4
    public static let small: CGFloat = 8
    public static let medium: CGFloat = 12
    public static let large: CGFloat = 16
    public static let huge: CGFloat = 20
}

public enum Radius {
    public static let control: CGFloat = 5
    public static let card: CGFloat = 7
}

/// 컨트롤의 높이
public enum Height {
    public static let control: CGFloat = 24
    public static let large: CGFloat = 52
}

@MainActor
public enum Typeface {
    /// 리본 묶음의 이름, 큰 단추의 이름
    public static let caption = NSFont.systemFont(ofSize: 10.5)
    public static let label = NSFont.systemFont(ofSize: 11)
    public static let body = NSFont.systemFont(ofSize: 12)
    public static let strong = NSFont.systemFont(ofSize: 12, weight: .semibold)
    public static let title = NSFont.systemFont(ofSize: 15, weight: .semibold)
    /// 상태줄처럼 숫자가 바뀌어도 옆 글자가 흔들리지 않아야 하는 곳
    public static let digits = NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular)
}
