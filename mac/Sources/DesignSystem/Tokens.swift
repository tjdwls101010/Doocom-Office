import AppKit

/// 색. 밝음과 어둠의 짝을 여기서만 정한다.
public enum Palette {
    /// 켜진 상태, 고른 것, 기본 단추에만 쓰는 하나뿐인 강조색. 그리는 뷰는 `NSView.accents`로 받아, 쓰지 않는 창에서는 회색이 된다.
    public static let accent = NSColor(name: nil) { chosen($0) ?? (isDark($0) ? rgb(0.40, 0.62, 1.0) : rgb(0.16, 0.42, 0.86)) }
    /// 바탕 위에 강조색으로 쓰는 글자와 그림
    static let accentInk = NSColor(name: nil) { ink($0, onFields: Look.now.cover == nil) }
    /// 칸의 색 위에 강조색으로 쓰는 글자(고른 카드의 이름). 어두운 유리에서는 칸이 바탕보다 밝아, 여기까지 한 색으로 맞추면 단추와 탭의 강조색이 흰색이 된다.
    static let accentInkOnField = NSColor(name: nil) { ink($0, onFields: true) }

    private static func ink(_ appearance: NSAppearance, onFields: Bool) -> NSColor {
        let (fill, dark) = (resolved(accent, appearance), isDark(appearance))
        let grounds = [chrome, panel].map { resolved($0, appearance) } + (Look.now.cover == nil ? [] : [worstGlass(isDark: dark)])
        // 칸의 색은 비칠 수 있다. 바탕에 얹어 보이는 색으로 견준다.
        let backs = grounds + (onFields ? grounds.map { Contrast.over(resolved(field, appearance), $0) } : [])
        // 옅은 면 위에서도 읽혀야 한다. 대비 증가에서는 그 면도 진해진다.
        let soft = backs.map { Contrast.over(resolved(accentSoft, appearance), $0) }
        return Contrast.legible(fill, on: backs + soft, toward: dark ? .white : .black, least: isRaised(appearance) ? 7 : 4.5)
    }
    /// 강조색 바탕 위의 글자. 희거나 검은 것 가운데 잘 읽히는 쪽이다.
    public static let onAccent = NSColor(name: nil) { appearance in
        let fill = resolved(accent, appearance)
        let black = rgb(0.06, 0.09, 0.16)
        return Contrast.ratio(.white, fill) >= Contrast.ratio(black, fill) ? .white : black
    }
    public static let accentSoft = NSColor(name: nil) { resolved(accent, $0).withAlphaComponent((isDark($0) ? 0.22 : 0.12) * (isRaised($0) ? 1.6 : 1)) }
    /// 쓰지 않는 창에서 강조색을 대신하는 회색과 그 위의 글자
    static let restingFill = pair(rgb(0.60, 0.61, 0.63), rgb(0.46, 0.47, 0.49))
    static let restingOn = pair(.white, .white)

    /// 시스템 설정에서 고른 강조색. '여러 색'이면 앱이 제 색을 쓰라는 뜻이라 없다. 이 앱은 자산 묶음을 만들지 않아 앱의 색을 시스템에 알릴 수 없으므로 직접 본다.
    private static func chosen(_ appearance: NSAppearance) -> NSColor? {
        systemAccent().map { resolved($0, appearance) }
    }

    /// 시험은 이 Mac의 설정 대신 이것을 바꾼다.
    nonisolated(unsafe) static var systemAccent: () -> NSColor? = { UserDefaults.standard.object(forKey: "AppleAccentColor") == nil ? nil : .controlAccentColor }

    /// 창틀이 스스로 칠하는 색. 리퀴드에서는 칠하지 않아 창의 바닥(`Backdrop`)이 비친다.
    public static let frame = NSColor(name: nil) { Look.now.cover == nil ? resolved(chrome, $0) : .clear }
    /// 설정처럼 창 전체가 판 하나인 창의 바탕
    public static let sheet = NSColor(name: nil) { Look.now.cover == nil ? resolved(panel, $0) : .clear }
    /// 덮는 색이 없을 때 유리가 가장 어두워지는(밝은 화면), 가장 밝아지는(어두운 화면) 정도. 흑백 격자를 뒤에 두고 잰 값이다. 창틀의 글자는 이 위에서도 읽혀야 한다.
    static func worstGlass(isDark: Bool) -> NSColor { isDark ? rgb(0.33, 0.33, 0.33) : rgb(0.82, 0.82, 0.82) }

    /// 리본·상태줄·사이드바의 바탕
    public static let chrome = pair(rgb(0.973, 0.975, 0.980), rgb(0.145, 0.149, 0.160))
    /// 대화상자와 떠 있는 판의 바탕
    public static let panel = pair(rgb(0.985, 0.986, 0.990), rgb(0.165, 0.169, 0.180))
    /// 글을 넣거나 고르는 칸의 바탕
    public static let field = pair(.white, rgb(0.215, 0.220, 0.235), glass: (rgb(1, 1, 1, 0.62), rgb(1, 1, 1, 0.10)))
    /// 맨 윗줄의 탭이 놓이는 바탕. 리본보다 어둡고 책상보다 밝아, 고른 탭의 판이 떠 보인다. 리퀴드에서는 칠하지 않는다.
    public static let strip = NSColor(name: nil) { Look.now.cover == nil ? resolved(stripFill, $0) : .clear }
    private static let stripFill = pair(rgb(0.918, 0.922, 0.932), rgb(0.112, 0.115, 0.124))
    /// 고르지 않은 탭과 고른 탭. 어두운 화면에서는 판의 색이 바탕과 가까워, 고른 것을 더 밝게 하고 나머지는 더 옅게 한다.
    public static let tab = pair(rgb(0, 0, 0, 0.05), rgb(1, 1, 1, 0.045))
    public static let chosen = pair(.white, rgb(0.270, 0.275, 0.292), glass: (rgb(1, 1, 1, 0.70), rgb(1, 1, 1, 0.20)))
    /// 종이가 놓이는 책상
    public static let desk = pair(rgb(0.905, 0.910, 0.920), rgb(0.090, 0.092, 0.100))

    public static let hairline = pair(rgb(0, 0, 0, 0.10), rgb(1, 1, 1, 0.12), contrast: 4.5)
    public static let fieldBorder = pair(rgb(0, 0, 0, 0.17), rgb(1, 1, 1, 0.17), contrast: 3)
    /// 빈 체크 상자의 둘레. 둘레가 유일한 모양이라 대비가 3 이상이다.
    public static let checkBorder = pair(rgb(0, 0, 0, 0.45), rgb(1, 1, 1, 0.42), contrast: 1.5)
    /// 띠 위에서 고른 장. 어두운 화면에서는 칸의 색이 띠의 색과 거의 같아 더 밝은 것을 쓴다.
    static let chosenTab = pair(.white, rgb(0.40, 0.405, 0.425))
    public static let hover = pair(rgb(0, 0, 0, 0.055), rgb(1, 1, 1, 0.09))
    public static let pressed = pair(rgb(0, 0, 0, 0.11), rgb(1, 1, 1, 0.16))

    /// 글자색은 놓이는 바탕 위에서 대비 4.5 이상이다. 꺼진 것만 예외다.
    public static let text = pair(rgb(0.11, 0.12, 0.14), rgb(0.93, 0.935, 0.95))
    public static let secondaryText = NSColor(name: nil) { appearance in
        // 비치는 바탕은 어디가 어두울지 모르므로 한 걸음 진하다.
        if isRaised(appearance) || Look.now.cover != nil { return isDark(appearance) ? (isRaised(appearance) ? rgb(0.86, 0.87, 0.90) : rgb(0.90, 0.905, 0.93)) : isRaised(appearance) ? rgb(0.20, 0.21, 0.24) : rgb(0.29, 0.31, 0.35) }
        return isDark(appearance) ? rgb(0.70, 0.715, 0.75) : rgb(0.36, 0.38, 0.42)
    }
    /// 먹색(`text`)으로 칠한 단추와 번호 위의 글자. 두컴 AI의 판에서만 쓴다.
    public static let onText = pair(.white, rgb(0.10, 0.105, 0.12))
    /// 두컴 AI의 판에 떠 있는 둥근 판. 리퀴드에서는 바탕이 옅게 비친다.
    public static let plate = pair(.white, rgb(0.205, 0.210, 0.225), glass: (rgb(1, 1, 1, 0.62), rgb(1, 1, 1, 0.10)))
    /// 꺼진 글과 안내하는 글은 비치지 않는 색이다. `NSTextField`는 초점이 없을 때 글을 겹쳐 그려, 비치는 색이면 초점이 있을 때보다 진해진다.
    public static let disabledText = pair(rgb(0.715, 0.718, 0.724), rgb(0.42, 0.425, 0.44))
    public static let placeholder = pair(rgb(0.44, 0.445, 0.455), rgb(0.655, 0.66, 0.675), glass: (rgb(0.33, 0.335, 0.345), rgb(0.90, 0.905, 0.915)))
    public static let danger = pair(rgb(0.78, 0.16, 0.14), rgb(1.0, 0.50, 0.46), glass: (rgb(0.64, 0.10, 0.08), rgb(1.0, 0.76, 0.72)))

    /// 바뀐 글: 새로 쓴 것과 빠진 것. 비치지 않는 바탕, 비치는 바탕, 고른 줄 위에서 모두 읽힌다.
    public static let added = pair(rgb(0.05, 0.40, 0.20), rgb(0.48, 0.86, 0.58), glass: (rgb(0.02, 0.27, 0.12), rgb(0.74, 1.0, 0.81)))
    public static let removed = pair(rgb(0.72, 0.13, 0.12), rgb(1.0, 0.62, 0.58), glass: (rgb(0.50, 0.05, 0.04), rgb(1.0, 0.86, 0.83)))

    /// 바뀐 줄의 바탕과, 그 안에서 바뀐 낱말의 한 겹 더 진한 바탕. 어두운 화면에서는 밝은 색을 옅게 얹지 않고 어두운 색을 얹는다. 밝히면 흰 글자가 묻히고, 대비 증가에서 진하게 할수록 더 묻힌다.
    public static let addedFill = pair(rgb(0.10, 0.60, 0.30, 0.13), rgb(0.02, 0.36, 0.14, 0.52))
    public static let addedWord = pair(rgb(0.10, 0.60, 0.30, 0.20), rgb(0.02, 0.46, 0.18, 0.62))
    public static let removedFill = pair(rgb(0.86, 0.16, 0.16, 0.11), rgb(0.38, 0.05, 0.05, 0.58))
    public static let removedWord = pair(rgb(0.86, 0.16, 0.16, 0.18), rgb(0.72, 0.10, 0.10, 0.66))

    private static func rgb(_ red: CGFloat, _ green: CGFloat, _ blue: CGFloat, _ alpha: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: red, green: green, blue: blue, alpha: alpha)
    }

    /// `contrast`는 시스템의 "대비 증가"를 켰을 때 선을 몇 배 진하게 할지고, `glass`는 창틀에 바탕화면이 비칠 때의 색이다.
    private static func pair(_ light: NSColor, _ dark: NSColor, contrast: CGFloat = 1, glass: (light: NSColor, dark: NSColor)? = nil) -> NSColor {
        NSColor(name: nil) { appearance in
            if let glass, Look.now.cover != nil { return isDark(appearance) ? glass.dark : glass.light }
            let color = isDark(appearance) ? dark : light
            return isRaised(appearance) && contrast > 1 ? color.withAlphaComponent(min(1, color.alphaComponent * contrast)) : color
        }
    }

    private static func match(_ appearance: NSAppearance) -> NSAppearance.Name { appearance.bestMatch(from: [.aqua, .darkAqua, .accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua]) ?? .aqua }
    private static func isDark(_ appearance: NSAppearance) -> Bool { [.darkAqua, .accessibilityHighContrastDarkAqua].contains(match(appearance)) }
    /// 시스템의 '대비 증가'를 켰는가
    private static func isRaised(_ appearance: NSAppearance) -> Bool { increasesContrast() || [.accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua].contains(match(appearance)) }

    /// 이름으로 만든 모습에는 대비 증가가 실리지 않아 시스템에도 묻는다. 시험은 이것을 바꾼다.
    nonisolated(unsafe) static var increasesContrast: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast }

    /// 그 모습에서의 실제 색
    static func resolved(_ color: NSColor, _ appearance: NSAppearance) -> NSColor {
        var own = color
        appearance.performAsCurrentDrawingAppearance { own = color.usingColorSpace(.sRGB) ?? color }
        return own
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
    /// 단추와 칸, 그림을 담은 카드
    public static let control: CGFloat = 5
    /// 컨트롤 안에서 테두리와 2pt 떨어진 것. 안쪽 반지름은 바깥 반지름에서 그 사이를 뺀 값이라야 곡선이 나란하다.
    public static let inner: CGFloat = 3
    /// 본문 위에 떠 있는 판
    public static let panel: CGFloat = 10
    /// 두컴 AI의 카드와 입력판, 그 안의 줄, 조각. 이 판만 둥글다.
    public static let card: CGFloat = 18
    public static let row: CGFloat = 12
    public static let chip: CGFloat = 8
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
    /// 두컴 AI의 판에서 읽는 글, 치는 글, 이름, 인사말
    public static let reading = NSFont.systemFont(ofSize: 13)
    public static let writing = NSFont.systemFont(ofSize: 14)
    public static let heading = NSFont.systemFont(ofSize: 14, weight: .semibold)
    public static let greeting = NSFont.systemFont(ofSize: 20, weight: .semibold)
    /// 상태줄처럼 숫자가 바뀌어도 옆 글자가 흔들리지 않아야 하는 곳
    public static let digits = NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular)
}
