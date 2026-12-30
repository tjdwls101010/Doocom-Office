import AppKit
import DesignSystem
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 옛 글과 지금 글의 두 줄
@MainActor
struct DiffLinesTests {
    private func spot(_ kind: ReviewSpot.Kind, _ changes: [TextChange], count: Int? = nil, label: String? = nil, before: String? = nil, after: String? = nil, number: Int = 1, look: ReviewSpot.Look? = nil, setting: String? = nil, places: Int = 1) -> ReviewSpot {
        ReviewSpot(ids: [UInt64(number)], number: number, kind: kind, at: "s1/p1", page: 1, label: label, before: before, after: after, changes: changes, changeCount: count ?? changes.count, written: [], cut: [], paragraphs: [], count: places, look: look, setting: setting, canRevert: true)
    }
    private func width(_ text: String) -> CGFloat { (text as NSString).size(withAttributes: [.font: Typeface.body]).width }

    @Test("바꾸면 두 줄, 더하거나 지우기만 하면 한 줄이다. 접으면 첫 토막만, 펼치면 모두 보이고 다 적지 못한 수를 말한다")
    func lines() {
        let (changed, added, gone) = (TextChange(before: "3억 원", after: "5억 원", head: "예산은 ", tail: "으로 정하고"), TextChange(before: "", after: "중간 점검은 9월에 연다."), TextChange(before: "매우 ", after: "", head: "값이 ", tail: "크다"))
        #expect(DiffLine.of(changed) == [DiffLine(sign: .removed, head: "예산은 ", body: "3억 원", tail: "으로 정하고"), DiffLine(sign: .added, head: "예산은 ", body: "5억 원", tail: "으로 정하고")])
        // 온통 새 글이면 낱말을 한 겹 더 칠하지 않는다.
        #expect(DiffLine.of(added) == [DiffLine(sign: .added, body: "중간 점검은 9월에 연다.", isWhole: true)])
        #expect(DiffLine.of(gone).map(\.sign) == [.removed] && DiffLine.of(gone)[0].text == "값이 매우 크다")
        // 띄어쓰기만 바뀐 것과 문단이 바뀐 자리도 보인다.
        #expect(DiffLine.of(TextChange(before: "", after: "  "))[0].body == "␣␣" && DiffLine.of(TextChange(before: "가\n나", after: ""))[0].body == "가 ⏎ 나")
        #expect(DiffLine.of(TextChange(before: "", after: "\n"))[0].body == "⏎" && ReviewWords.changes(spot(.text, [TextChange(before: " ", after: "  ")])) == "이전: 빈칸 1개, 지금: 빈칸 2개")
        // 글이 없는 표나 그림을 넣고 지운 곳은 갈래를 말한다. 다른 파일에는 지웠다고 하지 않는다.
        var placed = spot(.added, [], after: "")
        placed.addedObjects = ["table", "picture", "picture"]
        #expect(ReviewWords.summary(placed) == "그림 2개, 표 추가" && ReviewWords.summary(placed, isFile: true) == "그림 2개, 표 있음")
        #expect(ReviewWords.summary(spot(.removed, [], before: "")) == "빈 문단 삭제" && !ReviewWords.summary(spot(.removed, [], before: ""), isFile: true).contains("삭제"))
        let many = spot(.text, [changed, gone], count: 53)
        #expect(DiffLine.of(many, isOpen: false).count == 2 && DiffLine.of(many, isOpen: true).map(\.sign) == [.removed, .added, .removed, .plain])
        #expect(DiffLine.of(many, isOpen: true).last?.body == "이 밖에 51곳")
        #expect(DiffLine.of(spot(.moved, [], after: "옮긴 문단"), isOpen: false) == [DiffLine(sign: .plain, body: "이동: 옮긴 문단")])
        #expect(ReviewWords.spoken(many, isOpen: false, acts: nil) == "1번, 1쪽, 이전: 3억 원, 지금: 5억 원, 외 52곳")
    }

    @Test("좁으면 뒤의 말, 앞의 말, 바뀐 말의 끝 차례로 줄인다. 두 줄의 앞말은 똑같이 줄인다")
    func fitting() {
        let pair = DiffLine.of(TextChange(before: "3억 원", after: "5억 5천만 원", head: "올해 이용자가 늘어 예산은 ", tail: "으로 정하고 야간 운영을 확대한다"))
        let whole = pair.map { width($0.text) }.max()! + 1
        #expect(DiffLines.fitted(pair, in: whole).map(\.text) == pair.map(\.text))
        // 뒤의 말만 줄어든다.
        let less = DiffLines.fitted(pair, in: whole - 40)
        #expect(less.allSatisfy { $0.head == pair[0].head && $0.tail.hasSuffix("…") } && less.map(\.body) == pair.map(\.body))
        // 뒤의 말이 다 사라진 다음에 앞의 말이 줄어든다.
        let tight = DiffLines.fitted(pair, in: width(pair[1].body) + 40)
        #expect(tight[0].head.hasPrefix("…") && tight[0].head == tight[1].head && tight.map(\.body) == pair.map(\.body) && tight[1].tail.isEmpty)
        // 바뀐 말마저 넘치면 그 끝을 줄인다.
        let least = DiffLines.fitted(pair, in: 30)
        #expect(least[1].head.isEmpty && least[1].body.hasPrefix("5") && least[1].body.hasSuffix("…"))
        for room in stride(from: 24.0, to: 400, by: 7) { for own in DiffLines.fitted(pair, in: room) { #expect(width(own.text) <= room + 0.5, "\(room) \(own.text)") } }
    }

    @Test("400자 문단과 토막 50개에서도 카드의 줄이 넘치지 않는다")
    func large() throws {
        let long = String(repeating: "긴 글이 이어진다 ", count: 45).prefix(400)
        let many = spot(.text, (0..<50).map { TextChange(before: "값 \($0)", after: $0 % 5 == 0 ? String(long) : "새 값 \($0)", head: "앞의 말 ", tail: " 뒤의 말", isCut: $0 % 5 == 0) }, count: 70)
        let card = ChangeCard()
        card.update([many, spot(.removed, [TextChange(before: String(long), after: "")], number: 2)], opened: 2)
        let holder = NSView(frame: CGRect(x: 0, y: 0, width: AssistPanel.width - 32, height: 100))
        card.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(card)
        NSLayoutConstraint.activate([card.topAnchor.constraint(equalTo: holder.topAnchor), card.leadingAnchor.constraint(equalTo: holder.leadingAnchor), card.trailingAnchor.constraint(equalTo: holder.trailingAnchor)])
        holder.layoutSubtreeIfNeeded()
        for row in card.descendants(ChangeRow.self) {
            let lines = try #require(row.descendants(DiffLines.self).first)
            // 옛 글은 여기에만 있다. 끝까지 보인다.
            if let old = lines.lines.first(where: { $0.sign == .removed && $0.body.count > 300 }) {
                let needed = NSAttributedString(string: old.text, attributes: [.font: Typeface.body]).boundingRect(with: CGSize(width: lines.frame.width - 25, height: 10_000), options: [.usesLineFragmentOrigin]).height
                #expect(DiffLines([old], isCompact: false).height(in: lines.frame.width) >= needed)
            }
            #expect(abs(lines.frame.height - lines.height(in: lines.frame.width)) < 1 && row.bounds.contains(lines.convert(lines.bounds, to: row)), "\(lines.frame)")
        }
    }
}
