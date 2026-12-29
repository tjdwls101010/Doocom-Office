import Foundation

/// 목록에 보일 지난 대화 하나
struct RecordHit: Equatable {
    let record: AssistRecord
    /// 이 문서의 대화인가
    let isHere: Bool
    /// 제목이나 문서의 이름이 아닌 곳에서 찾았으면 찾은 말의 앞뒤
    var words: String?
}

/// 보관한 대화에서 문서의 이름과 요청과 답의 글을 찾는다. 이 Mac에서만 본다.
@MainActor
final class RecordFinder {
    /// 대화 하나의 글을 찾기 좋게 풀어 둔 것. 두지 않으면 칠 때마다 200개를 다시 풀게 된다.
    private struct Pages: Sendable {
        let record: AssistRecord
        let names: [Hangul.Letters]
        let texts: [(shown: String, letters: Hangul.Letters)]

        init(_ record: AssistRecord) {
            self.record = record
            names = [record.title, record.document].map(Hangul.Letters.init)
            texts = record.turns.flatMap { [$0.ask, Prose.bare($0.answer)] }.map { ($0, Hangul.Letters($0)) }
        }

        /// 이 말이 이름에 있으면 빈 글, 글에 있으면 그 앞뒤
        func find(_ pattern: Hangul.Pattern) -> String? {
            if names.contains(where: { pattern.first(in: $0) != nil }) { return "" }
            guard !pattern.isInitials else { return nil }
            return texts.first { pattern.firstWord(in: $0.letters) != nil }.flatMap { pattern.around(in: $0.shown) }
        }
    }
    private var known: [UUID: Pages] = [:]
    /// 풀고 있는 것들
    private var preparing: Set<UUID> = []
    /// 다 풀었다. 다시 찾으면 빠졌던 것까지 나온다.
    var onReady: () -> Void = {}
    /// 아직 풀지 않은 것이 있어, 찾은 것이 다가 아닌가
    private(set) var isPartial = false
    /// 이만큼(글자)까지는 치는 자리에서 푼다. 200개가 모두 길면 0.4초가 든다.
    private static let quick = 200_000

    /// `records`는 새것부터다. `query`가 비었으면 이 문서(`here`)의 것만, 아니면 모든 문서에서 찾아 이 문서의 것부터 준다.
    ///
    /// 친 그대로 있는 것뿐 아니라, 빈칸으로 나눈 낱말이 한 대화에 모두 있는 것도 맞는다.
    func find(_ query: String, in records: [AssistRecord], here: String?) -> [RecordHit] {
        // 답이 흘러나오는 동안 화면을 고칠 때마다 불린다. 달라진 것이 없으면 다시 찾지 않는다.
        if let last, last.query == query, last.here == here, last.records == records { return last.hits }
        let hits = search(query, in: records, here: here)
        last = (query, here, records, hits)
        return hits
    }
    private var last: (query: String, here: String?, records: [AssistRecord], hits: [RecordHit])?

    private func search(_ query: String, in records: [AssistRecord], here: String?) -> [RecordHit] {
        guard let whole = Hangul.Pattern(query) else { return records.filter { $0.file == here }.map { RecordHit(record: $0, isHere: true) } }
        var words = query.split(whereSeparator: \.isWhitespace).compactMap { Hangul.Pattern(String($0)) }
        // '예산 표'를 치는 도중의 '예산 ㅍ'이다. 첫소리는 답에서 찾지 않으므로, 넣으면 결과가 사라졌다 나타난다.
        if words.count > 1, words.last?.isInitials == true { words.removeLast() }
        let hasMany = query.split(whereSeparator: \.isWhitespace).count > 1
        let ids = Set(records.map(\.id))
        known = known.filter { ids.contains($0.key) }
        prepare(records, waits: true)
        isPartial = false
        let hits = records.compactMap { record -> RecordHit? in
            guard let pages = known[record.id], pages.record == record else {
                isPartial = true
                return nil
            }
            var found = pages.find(whole)
            if found == nil, hasMany {
                let each = words.map(pages.find)
                if !each.contains(where: { $0 == nil }) { found = each.compactMap { $0 }.first { !$0.isEmpty } ?? "" }
            }
            return found.map { RecordHit(record: record, isHere: record.file == here, words: $0.isEmpty ? nil : $0) }
        }
        return hits.filter(\.isHere) + hits.filter { !$0.isHere }
    }

    /// 목록을 열 때 부른다. 첫 글자를 치기 전에 뒤에서 풀어 둔다. `waits`면 짧은 것은 여기서 바로 푼다.
    func prepare(_ records: [AssistRecord], waits: Bool = false) {
        let unread = records.filter { known[$0.id]?.record != $0 }
        guard !unread.isEmpty else { return }
        let length = unread.reduce(0) { $1.turns.reduce($0) { $0 + $1.ask.utf8.count + $1.answer.utf8.count } }
        if waits, length < Self.quick { return unread.forEach { known[$0.id] = Pages($0) } }
        let new = unread.filter { !preparing.contains($0.id) }
        guard !new.isEmpty else { return }
        preparing.formUnion(new.map(\.id))
        Task { [weak self] in
            let own = await Task.detached(priority: .userInitiated) { new.map(Pages.init) }.value
            guard let self else { return }
            for one in own { self.known[one.record.id] = one }
            self.preparing.subtract(new.map(\.id))
            self.last = nil
            self.onReady()
        }
    }
}
