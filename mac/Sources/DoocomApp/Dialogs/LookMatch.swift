import DesignSystem
import DoocomKit

/// 서식 맞추기에서 고른 것: 어느 묶음을, 어느 모양으로, 어느 곳들을. 앱은 권하지 않고 찾아 보이기만 하므로 처음에는 아무것도 고르지 않는다.
struct LookMatch: Equatable {
    /// 모양이 갈린 묶음이 앞이다. 기호가 없는 글은 제목과 본문이 섞여 갈리는 것이 보통이라 그 뒤에 둔다.
    private(set) var kins: [Alike] = []
    private(set) var chosen: Int?
    /// 기준 모양. 지금 묶음의 몇 번째 모양인가다.
    private(set) var base: Int?
    /// 바꿀 문단들의 주소
    private(set) var marked: Set<String> = []

    var kin: Alike? { chosen.map { kins[$0] } }
    /// 모양이 갈린 묶음의 수. `kins`의 앞에서부터다.
    var splits: Int { kins.prefix { $0.looks.count > 1 }.count }

    /// 창의 머리에 적는 말. 기호가 없는 글이 갈린 것은 보통이라 세지 않는다.
    var summary: String {
        let marked = kins.filter { $0.mark != nil && $0.looks.count > 1 }.count
        return marked > 0 ? "같은 기호로 시작하는데 모양이 다른 묶음이 \(marked)개 있습니다" : splits > 0 ? "같은 기호로 시작하는 글은 모양이 모두 같습니다" : "모양이 다른 묶음이 없습니다"
    }

    init(_ all: [Alike] = []) {
        kins = Self.sorted(all)
        // 기호가 없는 글이 갈린 것은 보통이라, 그것뿐이면 고를 것을 권하지 않는다.
        chosen = kins.first.flatMap { $0.mark != nil && $0.looks.count > 1 ? 0 : nil }
    }

    private static func sorted(_ all: [Alike]) -> [Alike] {
        let order = { (own: Alike) in own.looks.count < 2 ? 2 : own.mark == nil ? 1 : 0 }
        return [0, 1, 2].flatMap { rank in all.filter { order($0) == rank } }
    }

    // MARK: 고르기

    mutating func choose(_ index: Int) {
        guard kins.indices.contains(index), index != chosen else { return }
        (chosen, base, marked) = (index, nil, [])
    }

    /// 기준을 고른다. 기준이 된 모양의 문단은 바꿀 것이 없으므로 체크가 풀린다.
    mutating func setBase(_ look: Int) {
        guard let kin, kin.looks.indices.contains(look) else { return }
        base = look
        marked.subtract(kin.looks[look].paragraphs.map(\.at))
    }

    /// 기준과 다른 문단들과 그 모양. 기준을 고르기 전에는 없다.
    var candidates: [(look: Alike.Look, paragraph: Alike.Paragraph)] {
        guard let kin, let base else { return [] }
        return kin.looks.enumerated().filter { $0.offset != base }.flatMap { _, look in look.paragraphs.map { (look, $0) } }
    }

    mutating func toggle(_ at: String) {
        guard candidates.contains(where: { $0.paragraph.at == at }) else { return }
        if marked.remove(at) == nil { marked.insert(at) }
    }

    var marksAll: Bool { !candidates.isEmpty && candidates.allSatisfy { marked.contains($0.paragraph.at) } }
    mutating func toggleAll() { marked = marksAll ? [] : Set(candidates.map(\.paragraph.at)) }

    // MARK: 문서가 바뀐 뒤

    /// 다시 센 것으로 바꾼다. 그대로 있는 것은 고른 채 둔다: 묶음은 자리와 기호로, 기준은 모양으로, 문단은 주소와 글로 알아본다. 앞에 문단이 끼면 주소가 밀려 다른 글이 골라질 수 있다. 같은 글의 문단이 늘거나 줄었으면 어느 것이 그 문단인지 알 수 없어 체크를 푼다. 간격까지 볼지를 바꿔 다시 센 것이면 모양의 값이 달라지므로, 기준은 그 모양이던 첫 문단이 든 것이다.
    mutating func renew(_ all: [Alike]) {
        let (old, oldBase) = (kin, base.flatMap { kin?.looks[$0] })
        let texts = Dictionary(candidates.map { ($0.paragraph.at, $0.paragraph.words) }) { first, _ in first }
        let count = { (kin: Alike?) in Dictionary((kin?.looks ?? []).flatMap(\.paragraphs).map { ($0.words, 1) }, uniquingKeysWith: +) }
        kins = Self.sorted(all)
        guard let old, let now = kins.firstIndex(where: { $0.zone == old.zone && $0.mark == old.mark }) else {
            self = LookMatch(all)
            return
        }
        (chosen, base) = (now, nil)
        let kept = marked
        marked = []
        guard let oldBase else { return }
        let look = kins[now].looks.firstIndex { ($0.para == nil) == (oldBase.para == nil) ? $0.char == oldBase.char && $0.para == oldBase.para : $0.paragraphs.contains { $0.at == oldBase.paragraphs.first?.at } }
        guard let look else { return }
        base = look
        let (was, own) = (count(old), count(kins[now]))
        marked = Set(candidates.map(\.paragraph).filter { kept.contains($0.at) && texts[$0.at] == $0.words && was[$0.words] == own[$0.words] }.map(\.at))
    }

    // MARK: 말과 명령

    static func name(_ kin: Alike) -> String {
        let zone = switch kin.zone { case .body: "본문"; case .contents: "목차"; case .appendix: "붙임"; case .table: "표 안"; case .box: "글상자" }
        // 한글의 기호 글꼴이 쓰는 글자는 화면의 글꼴로 그릴 수 없다.
        let isPrivate = kin.mark?.unicodeScalars.first.map(isPrivate) ?? false
        return "\(zone) · \(isPrivate ? "그림 글머리" : kin.mark ?? "기호 없음")"
    }

    private static func isPrivate(_ own: Unicode.Scalar) -> Bool { (0xE000...0xF8FF).contains(own.value) || own.value >= 0xF0000 }

    /// 목록에 적을 글. 한글의 기호 글꼴이 쓰는 글자는 빈 네모로 보여, 뜻만 남긴 점으로 바꾼다.
    static func shown(_ text: String) -> String { String(String.UnicodeScalarView(text.unicodeScalars.map { isPrivate($0) ? "▪" : $0 })) }

    /// 묶음 안에서 이 모양을 알아볼 말. 크기는 언제나, 나머지는 다른 모양과 다를 때만 적는다.
    static func told(_ look: Alike.Look, in kin: Alike) -> String {
        let varies = { (value: (Alike.Look) -> JSONValue?) in kin.looks.contains { value($0) != value(kin.looks[0]) } }
        let differs = { (key: String) in varies { $0.char[key] } }
        var out = [look.char["size"]?.string ?? ""]
        // 언어마다 글꼴이 다르면 한글의 것을 적는다. 한글까지 같으면 이 말로는 가려지지 않는다.
        let font = { (look: Alike.Look) in look.char["font"]?.string ?? look.char["font"]?["hangul"]?.string }
        let sameName = !varies { font($0).map(JSONValue.string) }
        if !sameName, let own = font(look) { out.append(own) }
        for (key, name) in [("bold", "진하게"), ("italic", "기울임")] where differs(key) && look.char[key]?.bool == true { out.append(name) }
        if differs("underline"), let own = look.char["underline"], own != "none" { out.append("밑줄") }
        if differs("strike"), let own = look.char["strike"], own != "none" { out.append("취소선") }
        if differs("color"), let own = look.char["color"]?.string.flatMap(ColorName.of) { out.append(own) }
        if differs("shade"), let own = look.char["shade"], own != "none" { out.append("음영") }
        if varies(\.para), let own = look.para {
            if let spacing = own["line_spacing"]?.object?.first { out.append("줄 간격 \(spacing.value.number.map { $0.formatted() + "%" } ?? spacing.value.string ?? "")") }
            for (key, name) in [("space_before", "위"), ("space_after", "아래")] { if let own = own[key]?.string, varies({ $0.para?[key] }) { out.append("\(name) \(own)") } }
        }
        // 이 말들로 가려지지 않는 차이도 있다.
        let known = out.filter { !$0.isEmpty }.joined(separator: " ")
        let shown: Set<String> = ["size", "font", "bold", "italic", "underline", "strike", "color", "shade"]
        let hidden = (look.char.object ?? [:]).keys.contains { !shown.contains($0) && differs($0) } || sameName && differs("font")
        return hidden ? known + " · 그 밖의 모양" : known
    }

    /// 단추의 말. 할 일을 그대로 말한다.
    var action: String {
        guard let kin, let base, !marked.isEmpty else { return "맞추기" }
        // 길면 단추가 창을 밀어낸다. 무엇인지는 고른 줄에 적혀 있다.
        let told = Self.told(kin.looks[base], in: kin).replacing(" · 그 밖의 모양", with: "")
        let look = told.count > 18 ? "고른 모양" : told
        // "검정으로", "진하게로". ㄹ 받침(8)은 "로"다.
        let final = look.unicodeScalars.last.flatMap { (0xAC00...0xD7A3).contains($0.value) ? ($0.value - 0xAC00) % 28 : nil } ?? 0
        return "\(marked.count)곳을 \(look)\(final == 0 || final == 8 ? "로" : "으로") 맞추기"
    }

    func operation(gaps: Bool) -> EngineOperation? {
        guard let kin, let base, !marked.isEmpty, let like = kin.looks[base].paragraphs.first else { return nil }
        let order = candidates.map(\.paragraph.at).filter(marked.contains)
        return EngineOperation("format.match", ["like": .string(like.at), "paragraphs": .array(order.map(JSONValue.string)), "gaps": .bool(gaps)])
    }
}
