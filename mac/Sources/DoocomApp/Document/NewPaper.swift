import DoocomKit

/// 새로 만들 수 있는 빈 문서들
enum NewPaper: CaseIterable {
    case blank, landscape

    var name: String { self == .blank ? "빈 문서" : "빈 문서(가로)" }
    var setup: [EngineOperation] { self == .blank ? [] : [EngineOperation("page.setup", ["at": "s1/p1", "set": ["landscape": true]])] }
}
