import CoreGraphics

/// 탭마다의 폭과 놓일 자리. 윈도우를 모르는 셈이다.
///
/// 모두 같은 폭에서 시작해 함께 줄고, 고른 탭은 덜 줄어든다. 더 줄일 수 없으면 뒤의 것을 줄에서 뺀다. 고른 탭은 늘 줄에 있다: 빠져 있던 것을 고르면 마지막 자리에 놓이고, 다른 탭으로 옮겨도 거기 남는다.
struct TabWidths: Equatable {
    static let (most, chosenLeast, least, gap): (CGFloat, CGFloat, CGFloat, CGFloat) = (200, 140, 96, 4)
    /// 이름을 고치는 탭이 넓어지는 한도
    static let naming: CGFloat = 360

    struct Place: Equatable {
        /// 묶음에서 몇째 문서인가
        let index: Int
        let (x, width): (CGFloat, CGFloat)
    }

    /// 마우스로 닫은 뒤 포인터가 줄에 있는 동안 지키는 폭. 다음 탭의 닫기가 포인터 아래로 온다.
    struct Held: Equatable { var chosen, other: CGFloat }

    /// 줄에 있는 탭. 보이는 차례다.
    private(set) var places: [Place] = []
    /// 줄에서 빠진 것이 있는가. 있으면 '모든 탭' 단추가 `more`만큼 차지한다.
    private(set) var hasMore = false
    /// 차례를 건너뛰어 마지막 자리에 놓인 탭. 다음 셈에 그대로 준다.
    private(set) var guest: Int?

    /// 탭이 쓴 폭
    var width: CGFloat { places.last.map { $0.x + $0.width } ?? 0 }

    /// `naming`은 고른 탭에서 이름을 고치고 있을 때 그 이름이 다 보이는 폭이다.
    init(count: Int, chosen: Int?, guest: Int? = nil, in room: CGFloat, more: CGFloat, naming: CGFloat? = nil, held: Held? = nil) {
        guard count > 0 else { return }
        let naming = naming.map { min($0, Self.naming) }
        /// `count`개를 이 폭에 놓을 때의 고른 탭과 나머지의 폭. 더 줄일 수 없으면 없다.
        func fitted(_ count: Int, _ room: CGFloat) -> (chosen: CGFloat, other: CGFloat)? {
            let gaps = Self.gap * CGFloat(count - 1)
            let even = min(Self.most, ((room - gaps) / CGFloat(count)).rounded(.down))
            let least = min(room, max(naming ?? 0, chosen == nil ? 0 : Self.chosenLeast))
            if even >= least { return even >= Self.least || count == 1 ? (even, even) : nil }
            guard count > 1 else { return (least, least) }
            let other = min(Self.most, ((room - gaps - least) / CGFloat(count - 1)).rounded(.down))
            return other >= Self.least ? (least, other) : nil
        }
        var (shown, widths) = (Array(0..<count), fitted(count, room))
        if widths == nil {
            hasMore = true
            let fits = (1..<count).last { fitted($0, room - more) != nil } ?? 1
            widths = fitted(fits, room - more)
            let last = chosen.flatMap { $0 >= fits - 1 ? $0 : nil } ?? guest.flatMap { $0 >= fits - 1 && $0 < count ? $0 : nil } ?? fits - 1
            self.guest = last >= fits ? last : nil
            shown = Array(0..<(fits - 1)) + [last]
        }
        var own = widths ?? (Self.chosenLeast, Self.least)
        if let held { own = (min(own.chosen, max(held.chosen, naming ?? 0)), min(own.other, held.other)) }
        var x: CGFloat = 0
        for index in shown {
            let width = index == chosen ? own.chosen : own.other
            places.append(Place(index: index, x: x, width: width))
            x += width + Self.gap
        }
    }
}
