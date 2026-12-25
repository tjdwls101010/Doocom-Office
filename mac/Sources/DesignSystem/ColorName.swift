import AppKit

/// 색을 눈으로 보지 않고도 알 수 있는 이름. 값은 `#rrggbb`다.
public enum ColorName {
    private static let hues: [(degrees: CGFloat, name: String)] = [(0, "빨강"), (20, "주황"), (41, "귤색"), (58, "노랑"), (119, "초록"), (169, "청록"), (198, "하늘"), (220, "파랑"), (266, "보라"), (324, "분홍"), (360, "빨강")]

    /// "진한 파랑", "회색 50%", "검정". 회색의 수는 검정이 든 만큼이다. 읽을 수 없는 값이면 `nil`이다.
    public static func of(_ hex: String) -> String? {
        guard let color = NSColor(hex: hex)?.usingColorSpace(.sRGB) else { return nil }
        let (saturation, brightness) = (color.saturationComponent, color.brightnessComponent)
        if saturation < 0.08 || brightness < 0.08 {
            let black = Int(((1 - brightness) * 100).rounded())
            return black <= 1 ? "흰색" : black >= 99 ? "검정" : "회색 \(black)%"
        }
        let degrees = color.hueComponent * 360
        let hue = hues.min { abs($0.degrees - degrees) < abs($1.degrees - degrees) }?.name ?? ""
        let tone = brightness < 0.5 ? "아주 진한 " : brightness < 0.78 ? "진한 " : saturation < 0.3 ? "아주 연한 " : saturation < 0.6 ? "연한 " : ""
        return tone + hue
    }
}
