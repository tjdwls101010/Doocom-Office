import DesignSystem
import Testing

/// 기대값은 1인치 = 72pt = 25.4mm에서 손으로 구했다.
struct MeasureTests {
    @Test("단위를 적으면 칸의 단위로 바꾼다")
    func converting() {
        #expect(Measure.parse("1in", in: .point) == 72)
        #expect(Measure.parse("25.4mm", in: .point) == 72)
        #expect(Measure.parse("72pt", in: .millimeter) == 25.4)
        #expect(Measure.parse("2.54cm", in: .millimeter) == 25.4)
        #expect(Measure.parse("10", in: .millimeter) == 10, "단위를 적지 않으면 칸의 단위다")
    }

    @Test("글자 단위는 그 글자의 크기를 따른다")
    func characters() {
        #expect(Measure.parse("2글자", in: .point, em: 11) == 22)
        #expect(Measure.parse("33pt", in: .character, em: 11) == 3)
    }

    @Test("비율은 길이로 바꾸지 않는다")
    func percent() {
        #expect(Measure.parse("160%", in: .percent) == 160)
        #expect(Measure.parse("160 ", in: .percent) == 160)
        #expect(Measure.parse("160pt", in: .percent) == nil)
        #expect(Measure.parse("50%", in: .point) == nil)
    }

    @Test("한글 입력기로 친 전각 숫자와 쉼표도 읽는다")
    func loose() {
        #expect(Measure.parse("１２．５", in: .point) == 12.5)
        #expect(Measure.parse("1,200", in: .point) == 1200)
        #expect(Measure.parse("-5 %", in: .percent) == -5)
        #expect(Measure.parse("열", in: .point) == nil)
        #expect(Measure.parse("", in: .point) == nil)
    }

    @Test("보일 때는 필요한 자리까지만 적는다")
    func text() {
        #expect(Measure.text(10, .point) == "10 pt")
        #expect(Measure.text(-90, .degree) == "-90°")
        #expect(Measure.text(12.5, .millimeter) == "12.5 mm")
        #expect(Measure.text(29.999, .millimeter) == "30 mm")
        #expect(Measure.text(100, .percent) == "100%")
        #expect(Measure.text(-0.001, .point) == "0 pt")
    }
}

/// 폭이 모자랄 때 무엇부터 접는가
struct FoldingTests {
    /// 중요한 차례는 글자 > 문단 > 편집
    private let groups = [
        Folding.Group(widths: [100, 60, 40], importance: 1),
        Folding.Group(widths: [200, 150, 40], importance: 3),
        Folding.Group(widths: [120, 90, 40], importance: 2),
    ]

    @Test("다 들어가면 접지 않는다")
    func fits() { #expect(Folding.levels(groups, in: 420) == [0, 0, 0]) }

    @Test("덜 중요한 것부터, 이름만 줄이는 단계를 먼저 쓴다")
    func order() {
        #expect(Folding.levels(groups, in: 419) == [1, 0, 0])
        #expect(Folding.levels(groups, in: 379) == [1, 0, 1])
        #expect(Folding.levels(groups, in: 349) == [1, 1, 1])
        #expect(Folding.levels(groups, in: 299) == [2, 1, 1])
        #expect(Folding.levels(groups, in: 279) == [2, 1, 2])
    }

    @Test("더 접을 수 없으면 모두 접은 채로 둔다")
    func tooNarrow() { #expect(Folding.levels(groups, in: 10) == [2, 2, 2]) }
}
