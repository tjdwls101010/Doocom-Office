import CoreGraphics

/// 폭이 모자랄 때 글자를 자르지 않고 묶음을 접는 규칙
public enum Folding {
    /// `widths`는 다 편 것부터 가장 접은 것까지다. `importance`가 작을수록 먼저 접는다.
    public struct Group: Sendable {
        public let widths: [CGFloat]
        public let importance: Int

        public init(widths: [CGFloat], importance: Int) { (self.widths, self.importance) = (widths, importance) }
    }

    /// 묶음마다 몇 단계까지 접을지. 모두 한 단계씩 줄인 뒤에야 누군가를 다음 단계로 접는다.
    public static func levels(_ groups: [Group], in available: CGFloat) -> [Int] {
        var levels = groups.map { _ in 0 }
        var width = groups.reduce(0) { $0 + ($1.widths.first ?? 0) }
        let order = groups.indices.sorted { groups[$0].importance < groups[$1].importance }
        for level in 1..<max(2, groups.map(\.widths.count).max() ?? 1) {
            for index in order where level < groups[index].widths.count {
                if width <= available { return levels }
                width -= groups[index].widths[levels[index]] - groups[index].widths[level]
                levels[index] = level
            }
        }
        return levels
    }
}
