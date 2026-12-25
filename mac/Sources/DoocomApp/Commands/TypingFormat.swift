import DesignSystem
import DoocomKit

/// 고른 글 없이 글자 모양을 바꾸면 문서가 아니라 이어서 칠 글의 모양이 바뀐다.
enum TypingFormat {
    static func set(for call: EngineCall, _ state: DocumentState) -> JSONValue? {
        guard let params = call.operations(state).first?.params else { return nil }
        switch call.commands {
        case [.charFormat]: return params["set"]
        // 엔진의 늘리고 줄이기는 있는 글자에만 하므로, 지금 값에 더한 값을 정해 준다.
        case [.charAdjust]:
            var set: JSONValue = [:]
            if let by = params["by"]?["size"]?.length(in: .point), let now = state.char.points("size") { set.set("size", .points(max(1, now + by))) }
            for key in ["spacing", "ratio"] {
                guard let by = params["by"]?[key]?.number, let each = state.char[key]?.object else { continue }
                let range: ClosedRange<Double> = key == "ratio" ? 50...200 : -50...50
                set.set(key, .object(each.mapValues { .number(min(max(($0.number ?? 0) + by, range.lowerBound), range.upperBound)) }))
            }
            return set
        default: return nil
        }
    }
}
