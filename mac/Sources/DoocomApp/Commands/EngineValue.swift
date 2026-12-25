import AppKit
import DesignSystem
import DoocomKit

/// 엔진이 쓰는 값의 꼴과 화면의 숫자 사이. 길이는 `"11pt"`나 `"82.5mm"`이고, 없는 것은 `"none"`이다.
extension JSONValue {
    static func points(_ value: Double) -> JSONValue { .string(plain(value) + "pt") }
    static func millimeters(_ value: Double) -> JSONValue { .string(plain(value) + "mm") }
    /// 단위가 있는 칸의 값
    static func length(_ value: Double, _ unit: MeasureUnit) -> JSONValue { unit == .millimeter ? .millimeters(value) : .points(value) }

    /// 엔진은 100분의 1포인트까지 안다.
    private static func plain(_ value: Double) -> String {
        let own = (value * 100).rounded() / 100 + 0
        return own == own.rounded() ? String(Int(own)) : String(own)
    }

    /// 길이면 그 단위의 수로
    func length(in unit: MeasureUnit) -> Double? { string.flatMap { Measure.parse($0, in: unit) } }
}

extension Properties {
    func points(_ path: String) -> Double? { self[path]?.length(in: .point) }
    /// 언어마다 있는 값이면 한글의 것
    func hangul(_ path: String) -> JSONValue? { self[path + ".hangul"] ?? self[path] }

    /// 글꼴은 언어마다 있다. 한글의 것을 말하고, 다른 언어의 것이 다르거나 섞였으면 `andMore`다.
    func font(_ path: String) -> (name: String?, andMore: Bool) {
        guard let each = self[path]?.object else { return (self[path]?.string, false) }
        let every = FormScope.languages.dropFirst().map { each[$0.key] }
        return (each["hangul"]?.string, !every.allSatisfy { $0 == every[0] })
    }

    /// 켜고 끄는 값: 참거짓이거나, 꺼지면 `"none"`이고 켜지면 다른 것
    func check(_ path: String) -> NSControl.StateValue {
        if isMixed(path) { return .mixed }
        switch self[path] {
        case .bool(let own): return own ? .on : .off
        case nil, .null, .string("none"): return .off
        default: return .on
        }
    }

    func check(_ path: String, is value: String) -> NSControl.StateValue { isMixed(path) ? .mixed : self[path]?.string == value ? .on : .off }
}

/// 표의 칸 범위 `r1c1:r2c3`. 줄과 칸은 1부터 센다.
struct CellSpan: Equatable {
    var rows: ClosedRange<Int>
    var columns: ClosedRange<Int>

    init(rows: ClosedRange<Int>, columns: ClosedRange<Int>) { (self.rows, self.columns) = (rows, columns) }

    init?(_ text: String) {
        let corners = text.split(separator: ":").map { corner in corner.dropFirst().split(separator: "c").compactMap { Int($0) } }
        guard let first = corners.first, let last = corners.last, first.count == 2, last.count == 2, first[0] <= last[0], first[1] <= last[1] else { return nil }
        self.init(rows: first[0]...last[0], columns: first[1]...last[1])
    }

    var text: String { "r\(rows.lowerBound)c\(columns.lowerBound):r\(rows.upperBound)c\(columns.upperBound)" }
}
