import Foundation

/// 숫자 칸의 단위
public enum MeasureUnit: String, Sendable, CaseIterable {
    case point = "pt"
    case millimeter = "mm"
    case percent = "%"
    case degree = "°"
    /// 그 자리 글자의 크기 하나
    case character = "글자"
    /// 단위가 없는 수(줄 수, 시작 번호)
    case count = ""
}

/// 사람이 친 "12.5mm"를 칸의 단위로 읽고, 값을 다시 글로 적는다.
public enum Measure {
    /// 길이의 이름마다 몇 포인트인가. 글자 하나는 `em`이다.
    private static let points: [String: Double] = ["pt": 1, "포인트": 1, "mm": 72 / 25.4, "밀리미터": 72 / 25.4, "cm": 72 / 2.54, "센티미터": 72 / 2.54, "in": 72, "인치": 72, "\"": 72]
    private static let characters: Set<String> = ["글자", "자", "ch", "em"]

    /// `unit`으로 바꾼 값. 읽을 수 없거나 길이와 비율처럼 서로 바꿀 수 없으면 `nil`이다.
    public static func parse(_ text: String, in unit: MeasureUnit, em: Double = 10) -> Double? {
        let plain = (text.applyingTransform(.fullwidthToHalfwidth, reverse: false) ?? text).replacing(",", with: "").trimmingCharacters(in: .whitespaces).lowercased()
        let digits = plain.prefix { $0.isASCII && ($0.isNumber || "+-.".contains($0)) }
        guard let number = Double(digits) else { return nil }
        let name = plain.dropFirst(digits.count).trimmingCharacters(in: .whitespaces)
        if name.isEmpty || name == unit.rawValue || unit == .degree && name == "도" { return number }
        let from = characters.contains(name) ? em : points[name]
        guard let from, let to = pointsPer(unit, em) else { return nil }
        return tidy(number * from / to)
    }

    /// 끄는 동안 보일 만큼만 줄인 밀리미터. 0.1mm까지다.
    public static func short(_ points: Double) -> String {
        let value = (points / 72 * 254).rounded() / 10
        return value == value.rounded() ? String(Int(value)) : String(value)
    }

    public static func text(_ value: Double, _ unit: MeasureUnit) -> String {
        let number = tidy(value, 100).formatted(.number.grouping(.never).precision(.fractionLength(0...2)).locale(Locale(identifier: "en_US_POSIX")))
        switch unit {
        case .count: return number
        case .percent, .degree: return number + unit.rawValue
        case .point, .millimeter, .character: return "\(number) \(unit.rawValue)"
        }
    }

    private static func pointsPer(_ unit: MeasureUnit, _ em: Double) -> Double? {
        switch unit {
        case .point, .millimeter: points[unit.rawValue]
        case .character: em
        case .percent, .degree, .count: nil
        }
    }

    /// 단위를 바꾸며 생긴 끝자리를 턴다. 음의 0도 0으로 만든다.
    private static func tidy(_ value: Double, _ scale: Double = 10000) -> Double { (value * scale).rounded() / scale + 0 }
}
