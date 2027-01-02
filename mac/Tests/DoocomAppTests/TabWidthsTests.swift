import Foundation
import Testing
@testable import DoocomApp

/// 탭의 폭. 기대값은 손으로 셌다: 탭 사이는 4, '모든 탭' 단추는 32.
///
/// 폭 640의 윈도우에서 탭이 쓸 수 있는 폭은 472, 1240은 1072, 1600은 1432다.
struct TabWidthsTests {
    private func fit(_ count: Int, _ chosen: Int?, _ room: CGFloat, guest: Int? = nil, naming: CGFloat? = nil, held: TabWidths.Held? = nil) -> TabWidths { TabWidths(count: count, chosen: chosen, guest: guest, in: room, more: 32, naming: naming, held: held) }
    private func widths(_ own: TabWidths) -> [CGFloat] { own.places.map(\.width) }

    @Test("모두 200에서 시작해 함께 줄고, 고른 탭은 140, 나머지는 96에서 멈춘다")
    func shrinking() {
        for room in [472, 1072, 1432] as [CGFloat] { #expect(widths(fit(1, 0, room)) == [200]) }
        #expect(widths(fit(2, 1, 472)) == [200, 200])
        #expect(widths(fit(5, 2, 1072)) == [200, 200, 200, 200, 200] && widths(fit(5, 2, 1432)) == [200, 200, 200, 200, 200])
        // (1072 − 5×4) ÷ 6 = 175.3
        #expect(widths(fit(6, 0, 1072)) == Array(repeating: 175, count: 6))
        // (1432 − 11×4) ÷ 12 = 115.7은 140보다 좁다. 고른 것이 140이고 나머지는 (1432 − 140 − 44) ÷ 11 = 113.5
        #expect(widths(fit(12, 3, 1432)) == [113, 113, 113, 140] + Array(repeating: 113, count: 8))
        #expect(!fit(12, 3, 1432).hasMore)
        // 문서가 아닌 탭을 보고 있으면 고른 것이 없어 모두 같다.
        #expect(widths(fit(12, nil, 1432)) == Array(repeating: 115, count: 12))
    }

    @Test("더 줄일 수 없으면 뒤의 것을 빼고 단추의 자리를 둔다")
    func overflowing() {
        // 472 − 32 = 440. 고른 것 140에 96+4가 셋 들어간다.
        #expect(widths(fit(5, 0, 472)) == [140, 96, 96, 96] && fit(5, 0, 472).hasMore && fit(5, 0, 472).places.map(\.index) == [0, 1, 2, 3])
        // 1072 − 32 = 1040. 140에 아홉
        #expect(fit(12, 0, 1072).places.count == 10 && widths(fit(12, 0, 1072)).dropFirst().allSatisfy { $0 == 96 })
        // 1432 − 32 = 1400. 140에 열둘이 들어가고 (1400 − 140 − 48) ÷ 12 = 101
        #expect(widths(fit(30, 0, 1432)) == [140] + Array(repeating: 101, count: 12))
        #expect(fit(30, 0, 472).places.count == 4)
        // 고른 것이 없으면 넷이 (440 − 12) ÷ 4 = 107
        #expect(widths(fit(5, nil, 472)) == [107, 107, 107, 107])
    }

    @Test("빠져 있던 탭을 고르면 마지막 자리에 놓이고, 다른 탭으로 옮겨도 그 자리에 남는다. 마지막에 있던 것은 대신 빠진다")
    func guests() {
        let pulled = fit(12, 11, 472)
        #expect(pulled.places.map(\.index) == [0, 1, 2, 11] && widths(pulled) == [96, 96, 96, 140] && pulled.guest == 11)
        let moved = fit(12, 1, 472, guest: pulled.guest)
        #expect(moved.places.map(\.index) == [0, 1, 2, 11] && widths(moved) == [96, 140, 96, 96] && moved.guest == 11)
        #expect(fit(12, 7, 472, guest: 11).places.map(\.index) == [0, 1, 2, 7])
        // 제 차례인 넷째를 고르면 손님이 물러난다.
        #expect(fit(12, 3, 472, guest: 11).places.map(\.index) == [0, 1, 2, 3] && fit(12, 3, 472, guest: 11).guest == nil)
        // 손님이 닫혔으면 차례대로다. 모두 들어가면 손님이 없다.
        #expect(fit(6, 0, 472, guest: 11).places.map(\.index) == [0, 1, 2, 3])
        #expect(fit(3, 0, 472, guest: 2).guest == nil)
    }

    @Test("이름을 고치는 동안 그 탭은 이름만큼 360까지 넓어지고 이웃이 비켜선다")
    func naming() {
        // (1072 − 300 − 16) ÷ 4 = 189
        #expect(widths(fit(5, 2, 1072, naming: 300)) == [189, 189, 300, 189, 189])
        #expect(widths(fit(5, 2, 1072, naming: 900)) == [174, 174, 360, 174, 174])
        // 이름이 짧으면 그대로다.
        #expect(widths(fit(5, 2, 1072, naming: 120)) == [200, 200, 200, 200, 200])
        #expect(widths(fit(1, 0, 472, naming: 300)) == [300])
        // 440에 360이면 이웃이 설 자리가 없다.
        #expect(widths(fit(5, 2, 472, naming: 360)) == [360] && fit(5, 2, 472, naming: 360).places.map(\.index) == [2])
    }

    @Test("마우스로 닫은 뒤에는 폭이 그대로라, 다음 탭이 같은 자리에 온다")
    func holding() {
        let before = fit(12, 3, 1432)
        let after = fit(11, 3, 1432, held: .init(chosen: 140, other: 113))
        #expect(widths(after) == [113, 113, 113, 140] + Array(repeating: 113, count: 7))
        #expect(after.places[3].x == before.places[3].x)
        #expect(widths(fit(2, 0, 1432, held: .init(chosen: 140, other: 113))) == [140, 113])
        // 넘쳐 있었으면 빠져 있던 것이 들어온다.
        #expect(fit(29, 0, 1432, held: .init(chosen: 140, other: 101)).places.count == 13)
    }

    @Test("어떤 수와 폭에서도 고른 탭은 줄에 있고, 합은 폭을 넘지 않으며, 서로 겹치지 않는다")
    func always() {
        for room in stride(from: CGFloat(200), through: 1500, by: 37) {
            for count in 1...32 {
                for chosen in [0, count / 2, count - 1] {
                    for naming in [nil, 250, 360] as [CGFloat?] {
                        let own = fit(count, chosen, room, guest: count - 1, naming: naming)
                        #expect(own.places.contains { $0.index == chosen } && own.width <= room - (own.hasMore ? 32 : 0), "\(count) \(chosen) \(room) \(naming ?? 0): \(own)")
                        #expect(zip(own.places, own.places.dropFirst()).allSatisfy { $0.x + $0.width + 4 == $1.x })
                        #expect(Set(own.places.map(\.index)).count == own.places.count && own.hasMore == (own.places.count < count))
                    }
                }
            }
        }
    }
}
