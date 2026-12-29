import DoocomKit
import Foundation

/// 엔진이 센 것을 사람의 말로. AI가 한 말이 아니라 앞뒤 문서를 견준 사실만 적는다.
enum ReviewWords {
    /// 카드 위의 한 줄: 쪽수, 서식, 숫자. 달라진 것이 앞이고, 그대로인 것은 견준 것만 말한다.
    static func facts(_ report: ReviewReport?, pages: (before: Int, after: Int)) -> String {
        guard let report else { return pages.before == pages.after ? "눈에 보이는 것은 그대로입니다" : "\(pages.before)쪽 → \(pages.after)쪽" }
        var (changed, kept): ([String], [String]) = ([], [])
        if let left = report.unfilled {
            if left.count > 0 { changed.append("아직 채우지 않은 곳 \(left.count)곳" + (report.unfilledPage.map { "(\($0)쪽\(left.count > 1 ? "부터" : ""))" } ?? "")) }
            if !left.samples.isEmpty { changed.append("보기 값이 남은 표나 차트 \(left.samples.count)개") }
        }
        // 새로 만든 문서에는 그대로인 것이 없다.
        if report.spots.contains(where: { $0.kind == .begun }), report.spots.count == 1 { return (["새 문서 \(pages.after)쪽"] + changed).joined(separator: " · ") }
        if pages.before == pages.after { kept.append("쪽수") } else { changed.append("\(pages.before)쪽 → \(pages.after)쪽") }
        if report.looksKept { kept.append("서식") }
        let (moved, lost) = (report.figures.filter { $0.after != nil }, report.figures.filter { $0.after == nil })
        if report.figures.isEmpty { kept.append("원래 있던 숫자") }
        if let first = moved.first { changed.append("숫자 \(moved.count)곳이 바뀜: \(first.before) → \(first.after ?? "")\(moved.count > 1 ? " 등" : "")") }
        if let first = lost.first { changed.append("숫자 \(lost.count)개가 없어짐: \(first.before)\(lost.count > 1 ? " 등" : "")") }
        let rest = kept.isEmpty ? nil : kept.joined(separator: ", ") + (kept.last == "서식" ? "은" : "는") + " 그대로입니다"
        return (changed + [rest].compactMap { $0 }).joined(separator: " · ")
    }

    /// AI가 읽은 뒤에 사람이 고친 곳을 말하는 한 줄
    struct Outdated: Equatable {
        /// 곳을 뺀 말. 화면을 읽어 주는 기능이 말한다.
        let said: String
        /// 곳을 답에서처럼 `[주소]`로 적은 말과, 그때의 쪽 번호로 굳힌 말
        let told, settled: String
    }

    /// 쪽마다 처음 한 곳만, 다섯 쪽까지 적는다.
    static func outdated(_ own: DoocomKit.Outdated) -> Outdated? {
        guard own.count > 0 else { return nil }
        var pages: [(page: Int, at: String)] = []
        for spot in own.spots { if let page = spot.page, !pages.contains(where: { $0.page == page }) { pages.append((page, spot.at)) } }
        let said = "AI가 읽은 후 편집한 곳이 \(own.count)곳 있습니다"
        let whole = { (name: ((page: Int, at: String)) -> String) in ([said] + pages.prefix(5).map(name)).joined(separator: " · ") + (pages.count > 5 ? " 등" : "") }
        return Outdated(said: said, told: whole { "[\($0.at)]" }, settled: whole { "\($0.page)쪽" })
    }

    /// 접힌 줄의 왼쪽(이름)과 오른쪽(값)
    static func line(_ spot: ReviewSpot) -> (name: String, value: String) {
        let place = spot.label?.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces) ?? spot.page.map { "\($0)쪽" } ?? ""
        let one = { (text: String?) in text?.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }.joined(separator: " ") ?? "" }
        let (before, after) = (one(spot.before), one(spot.after))
        switch spot.kind {
        case .text:
            guard let (old, new) = changed(spot) else { return (place, after.isEmpty ? "삭제: \(before)" : after) }
            // 좁은 줄이라 앞말이 길면 바뀐 말이 잘린다. 바뀐 말부터 보인다.
            return (place, one(new.body.isEmpty ? "삭제: \(old.body)" : (new.head.count > 4 ? "…" : new.head) + new.body + new.tail))
        case .added: return (place, after.isEmpty ? (spot.count > 1 ? "새 문단 \(spot.count)개" : "빈 문단 추가") : spot.count > 1 ? "\(after) · 새 문단 \(spot.count)개" : after)
        case .removed: return (place, before.isEmpty ? "빈 문단 삭제" : "삭제: \(before)")
        case .rebuilt: return (place, after.isEmpty ? "표나 문단의 구성이 바뀜" : after)
        case .moved: return (place, after.isEmpty ? "문단 이동" : "이동: \(after)")
        case .setting: return ("설정", [spot.setting, spot.label].compactMap { $0 }.joined(separator: " "))
        case .look: return (place, look(spot))
        case .filled: return ("", "템플릿 채우기 · \(spot.count)곳")
        case .begun: return ("", after.isEmpty ? "새 문서" : "새 문서 · \(after)")
        }
    }

    /// 글에서 바뀐 부분과, 어디인지 알 만큼의 앞뒤
    struct Excerpt: Equatable {
        var head = "", body = "", tail = ""
        var text: String { head + body + tail }
    }

    /// 고친 글에서 바뀐 부분만. 문단을 통째로 보이면 무엇이 달라졌는지 다시 찾아야 한다. 새로 쓴 글이나 지운 글이면 `nil`이다.
    static func changed(_ spot: ReviewSpot) -> (old: Excerpt, new: Excerpt)? {
        let (old, new) = (Array((spot.before ?? "").trimmingCharacters(in: .whitespacesAndNewlines)), Array((spot.after ?? "").trimmingCharacters(in: .whitespacesAndNewlines)))
        guard spot.kind == .text, !old.isEmpty, !new.isEmpty, old != new else { return nil }
        let most = min(old.count, new.count)
        var (head, tail) = (0, 0)
        while head < most, old[head] == new[head] { head += 1 }
        while tail < most - head, old[old.count - 1 - tail] == new[new.count - 1 - tail] { tail += 1 }
        // 낱말의 가운데에서 나누지 않는다.
        while head > 0, !old[head - 1].isWhitespace { head -= 1 }
        func splits(_ own: [Character]) -> Bool { own.count > tail && !own[own.count - tail].isWhitespace && !own[own.count - tail - 1].isWhitespace }
        while tail > 0, splits(old) || splits(new) { tail -= 1 }
        // 앞뒤는 낱말 두어 개만 남긴다.
        func near(_ own: ArraySlice<Character>, _ isHead: Bool) -> String {
            guard own.count > 14 else { return String(own) }
            let cut = isHead ? own.suffix(12) : own.prefix(12)
            let words = isHead ? cut.firstIndex(where: \.isWhitespace).map { cut[($0 + 1)...] } ?? cut : cut.lastIndex(where: \.isWhitespace).map { cut[..<$0] } ?? cut
            return isHead ? "…" + String(words) : String(words) + "…"
        }
        func cut(_ own: [Character]) -> Excerpt { Excerpt(head: near(own[..<head], true), body: String(own[head..<(own.count - tail)]), tail: near(own[(own.count - tail)...], false)) }
        return (cut(old), cut(new))
    }

    /// `글꼴 → 맑은 고딕 · 본문 498문단, 표 안 349문단은 그대로`
    static func look(_ spot: ReviewSpot) -> String {
        guard let own = spot.look else { return "모양이 바뀜" }
        var changes: [String] = own.style.map { ["스타일 → \($0)"] } ?? []
        for (set, names) in [(own.char, charNames), (own.para, paraNames)] {
            for (key, value) in (set.object ?? [:]).sorted(by: { ($0.key == "font" ? "" : $0.key) < ($1.key == "font" ? "" : $1.key) }) { changes.append(named(key, names[key] ?? "기타 모양", value)) }
        }
        changes += own.object
        if own.mixed { changes.append("글자마다 다른 모양") }
        let more = changes.count > 3 ? " 외 \(changes.count - 3)가지" : ""
        var scope = [own.body > 0 ? "본문 \(own.body)문단" : nil, own.inside > 0 ? "표와 글상자 안 \(own.inside)문단" : nil].compactMap { $0 }
        // 바꾸지 않은 예외를 말해야 무엇이 빠졌는지 안다. 한두 문단만 바꾼 것이면 나머지는 말하지 않는다.
        if own.inside == 0, own.othersInside > 0, own.body > 5 { scope.append("표와 글상자 안 \(own.othersInside)문단은 그대로") }
        if own.body == 0, own.othersBody > 0, own.inside > 5 { scope.append("본문 \(own.othersBody)문단은 그대로") }
        return ([changes.prefix(3).joined(separator: ", ") + more] + (own.body + own.inside > 1 ? [scope.joined(separator: ", ")] : [])).filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// 엔진이 다르게 적는 값은 대화상자에 보이는 대로 말한다.
    private static func named(_ key: String, _ name: String, _ value: JSONValue) -> String {
        switch (key, value) {
        // 엔진은 줄이는 양을, 화면은 남기는 비율을 적는다.
        case ("condense", .number(let own)): "\(name) → \((100 - own).formatted())%"
        case ("ratio", .number), ("spacing", .number), ("relative_size", .number), ("offset", .number): told(name, value) + "%"
        case ("emphasis", .number(let own)): own == 0 ? "\(name) 없음" : "\(name) 바뀜"
        case ("ratio", .object(let own)), ("spacing", .object(let own)), ("relative_size", .object(let own)), ("offset", .object(let own)): Set(own.values.compactMap(\.number)).count == 1 ? told(name, value) + "%" : "\(name) 바뀜"
        default: told(name, value)
        }
    }

    private static func told(_ name: String, _ value: JSONValue) -> String {
        switch value {
        case .bool(let own): return own ? "\(name) 켬" : "\(name) 끔"
        case .string(let own): return "\(name) → \(valueNames[own] ?? own)"
        case .number(let own): return "\(name) → \(own.formatted())"
        case .object(let own):
            // 언어마다의 글꼴이 모두 같으면 하나로 말한다.
            if own.count > 1, let only = own.first?.value, own.values.allSatisfy({ $0 == only }) { return told(name, only) }
            if own.count == 1, let only = own.first { return told(name, only.value) + (only.key == "percent" ? "%" : "") }
            return "\(name) 바뀜"
        default: return "\(name) 바뀜"
        }
    }

    private static let charNames = [
        "font": "글꼴", "size": "글자 크기", "bold": "진하게", "italic": "기울임", "underline": "밑줄", "strike": "취소선", "color": "글자 색", "shade": "음영 색", "ratio": "장평", "spacing": "자간",
        "relative_size": "상대 크기", "offset": "글자 위치", "outline": "외곽선", "shadow": "그림자", "script": "첨자", "relief": "양각·음각", "font_space": "빈칸을 글꼴에 맞추기", "kerning": "커닝", "emphasis": "강조점", "border": "글자 테두리",
    ]
    private static let paraNames = [
        "alignment": "정렬", "line_spacing": "줄 간격", "indent": "첫 줄 들여쓰기", "margin_left": "왼쪽 여백", "margin_right": "오른쪽 여백", "space_before": "문단 위 간격", "space_after": "문단 아래 간격", "condense": "최소 공백", "tabs": "탭", "border": "문단 테두리",
        "keep_with_next": "다음 문단과 함께", "keep_lines": "문단 보호", "widow_orphan": "외톨이줄 보호", "page_break_before": "문단 앞에서 쪽 나눔",
        "hangul_break": "한글의 줄 나눔", "latin_break": "영어의 줄 나눔", "vertical_alignment": "세로 정렬", "font_line_height": "글꼴에 어울리는 줄 높이", "snap_to_grid": "줄 격자 쓰기", "wrap": "한 줄로 입력", "space_hangul_latin": "한글과 영어 사이 간격", "space_hangul_digit": "한글과 숫자 사이 간격",
        "border_padding": "테두리 안 여백", "border_connect": "테두리 잇기", "border_ignore_margin": "테두리가 여백을 무시",
    ]
    private static let valueNames = ["left": "왼쪽", "center": "가운데", "right": "오른쪽", "justify": "양쪽", "distribute": "배분", "distribute_words": "나눔", "none": "없음", "raised": "양각", "sunken": "음각", "superscript": "위 첨자", "subscript": "아래 첨자", "top": "위", "bottom": "아래", "baseline": "글꼴 기준"]

    /// 카드에서 앞에 둘 차례. 바뀐 숫자가 든 곳이 맨 앞이다.
    static func ordered(_ report: ReviewReport) -> [ReviewSpot] {
        let figures = Set(report.figures.map(\.at))
        let hasFigure = { (spot: ReviewSpot) in figures.contains(spot.at) }
        return report.spots.filter(hasFigure) + report.spots.filter { !hasFigure($0) }
    }

    /// 화면을 읽어 주는 기능이 카드의 줄을 읽는 말
    static func spoken(_ spot: ReviewSpot, isOpen: Bool = false) -> String {
        let own = line(spot)
        let old = isOpen ? (changed(spot)?.old.text ?? spot.before).map { "앞의 글: \($0)" } : nil
        return (["\(spot.number)번", own.name, own.value, old ?? ""] + [spot.canRevert ? "수락과 되돌리기 있음" : "수락 있음"]).filter { !$0.isEmpty }.joined(separator: ", ")
    }
}

/// 막혔을 때의 말: 무엇이 일어났는지와 다음에 할 일 하나
struct AssistTrouble: Equatable {
    enum Remedy: Equatable {
        case again, otherAgent, checkLogin(command: String), settings, goTo(String)
    }

    static let stopped = AssistTrouble("요청을 중단했습니다. 문서는 변경되지 않았습니다.", .again)

    var told: String
    var remedy: Remedy?
    /// AI의 도구가 한 말 그대로. 펼쳐 볼 때만 보인다.
    var original = ""

    init(_ told: String, _ remedy: Remedy? = nil, original: String = "") { (self.told, self.remedy, self.original) = (told, remedy, original) }

    static func failed(_ reason: AssistEvent.Reason, _ agent: AssistAgent, until: Date?, said: String, now: Date = .now) -> AssistTrouble {
        // 셋 다 홀소리로 끝나게 읽는 이름이다.
        let name = AssistCenter.name(agent.kind)
        return switch reason {
        case .missing: AssistTrouble("\(name)를 찾을 수 없습니다. 삭제했거나 이동했을 수 있습니다.", .settings, original: said)
        case .signedOut: AssistTrouble("\(name)에서 로그아웃되었습니다. ‘로그인…’을 클릭하면 터미널이 열립니다. 로그인한 후 돌아와 ‘다시 시도’를 클릭하세요.", .checkLogin(command: agent.login), original: said)
        case .limit: AssistTrouble("\(name)의 사용 한도에 도달했습니다.\(until.map { " \(time($0, now))에 재설정됩니다." } ?? "")", .otherAgent, original: said)
        case .model: AssistTrouble("선택한 모델을 사용할 수 없습니다. 다른 모델을 선택하세요.", .settings, original: said)
        case .lost: AssistTrouble("\(name)와의 연결이 끊어졌습니다. 문서는 변경되지 않았습니다.", .again, original: said)
        case .outside: AssistTrouble("\(name)가 문서 외부에 접근하려고 하여 중단했습니다. 문서는 변경되지 않았습니다.", .again, original: said)
        case .silent: AssistTrouble("90초 동안 응답이 없어 중단했습니다. 문서는 변경되지 않았습니다.", .again, original: said)
        case .broken: AssistTrouble("\(name)가 응답할 수 없습니다. 문서는 변경되지 않았습니다.", .again, original: said)
        }
    }

    /// 오늘이면 시각만, 아니면 날짜까지
    static func time(_ date: Date, _ now: Date, calendar: Calendar = .current) -> String {
        let style = Date.FormatStyle(locale: Locale(identifier: "ko_KR"), calendar: calendar, timeZone: calendar.timeZone)
        return calendar.isDate(date, inSameDayAs: now) ? date.formatted(style.hour().minute()) : date.formatted(style.month().day().hour().minute())
    }
}

/// 비어 있을 때 보이는 할 일. 고른 것에 따라 정해져 있고 AI를 부르지 않는다.
struct AssistIdea: Equatable {
    let icon: String
    let title: String
    /// 누르면 보낼 부탁
    let ask: String

    enum Focus: Equatable { case none, text, table }

    /// 문서를 고치는 일인가. 답만 하는 모드에서는 권하지 않는다.
    var edits = true
    /// 보내지 않고 입력칸에 넣는다. 사람이 메모를 이어 붙여야 하는 일이다.
    var isDraft = false

    /// 고른 것이 없을 때의 인사말
    static func hello(_ focus: Focus, _ stage: DocumentStage) -> String {
        switch (focus, stage) {
        case (.table, _): "선택한 표를\n어떻게 할까요?"
        case (.text, _): "선택한 글을\n어떻게 할까요?"
        case (.none, .template): "무엇으로\n채울까요?"
        case (.none, .blank): "무엇을\n쓸까요?"
        case (.none, _): "이 문서에서\n무엇을 할까요?"
        }
    }

    /// 채울 것이 있는 문서에서는 메모를 받는 일이 먼저다.
    static func placeholder(_ stage: DocumentStage) -> String { [.blank, .template].contains(stage) ? "메모를 붙이거나 파일을 끌어 놓으세요" : "요청할 내용을 입력하세요" }

    /// 메모를 이어 붙일 말
    private static func draft(_ icon: String, _ title: String, _ ask: String) -> AssistIdea { AssistIdea(icon: icon, title: title, ask: ask + "\n\n", isDraft: true) }

    static func ideas(_ focus: Focus, _ stage: DocumentStage, canEdit: Bool = true, hasPicture: Bool = false) -> [AssistIdea] {
        let whatToTell = AssistIdea(icon: "questionmark.circle", title: "무엇을 알려 줘야 하는지 묻기", ask: "이 템플릿을 채우려면 내가 무엇을 알려 줘야 하는지 물어봐 줘. 문서는 고치지 마.", edits: false)
        // 붙인 그림이 있으면 그것으로 할 일이 먼저다. 문서에 넣을 수 있다는 것을 알 길이 여기뿐이다.
        if hasPicture, canEdit, focus == .none {
            let put = AssistIdea(icon: "photo.on.rectangle", title: "붙인 그림을 문서에 넣기", ask: "붙인 그림을 이 문서의 알맞은 곳에 넣고 캡션을 달아 줘. 다른 글은 그대로 둬.")
            return Array(([put] + ideas(focus, stage, canEdit: canEdit)).prefix(4))
        }
        if focus == .none, stage == .template { return (canEdit ? [draft("square.and.pencil", "메모로 이 템플릿 채우기", "아래 내용으로 이 템플릿을 채워 줘.")] : []) + [whatToTell] }
        if focus == .none, stage == .blank {
            guard canEdit else { return [AssistIdea(icon: "questionmark.circle", title: "무엇을 준비하면 되는지 묻기", ask: "보고서, 공문, 회의록을 쓰려면 저마다 무엇을 준비하면 되는지 짧게 알려 줘. 문서는 고치지 마.", edits: false)] }
            return [
                draft("doc.text", "메모로 보고서 쓰기", "아래 내용으로 보고서를 써 줘."), draft("envelope", "메모로 공문 쓰기", "아래 내용으로 공문을 써 줘."),
                draft("person.2", "메모로 회의록 쓰기", "아래 내용으로 회의록을 써 줘."),
            ]
        }
        let hasBlanks = stage == .form
        let fill = AssistIdea(icon: "square.and.pencil", title: "양식 채우기", ask: "이 양식에 무엇을 채워야 하는지 살펴보고, 내가 알려 줘야 할 것을 물어봐 줘.", edits: false)
        let own: [AssistIdea] = switch focus {
        case .text: [
                AssistIdea(icon: "arrow.down.right.and.arrow.up.left", title: "짧고 또렷하게 다듬기", ask: "선택한 글을 뜻은 그대로 두고 더 짧고 또렷하게 다듬어 줘."),
                AssistIdea(icon: "building.columns", title: "공문서 말투로 바꾸기", ask: "선택한 글을 공문서에 맞는 말투로 바꿔 줘. 내용은 그대로 둬."),
                AssistIdea(icon: "checkmark.circle", title: "맞춤법과 띄어쓰기 고치기", ask: "선택한 글의 맞춤법과 띄어쓰기를 고쳐 줘. 다른 것은 바꾸지 마."),
                AssistIdea(icon: "text.alignleft", title: "쉽게 풀어 설명하기", ask: "선택한 글이 무슨 뜻인지 쉬운 말로 설명해 줘. 문서는 고치지 마.", edits: false),
                AssistIdea(icon: "number", title: "앞뒤 숫자가 맞는지 보기", ask: "선택한 글의 숫자가 문서의 다른 곳과 맞는지 살펴봐 줘. 고치지는 말고 어긋난 곳만 알려 줘.", edits: false),
            ]
        case .table: [
                AssistIdea(icon: "sum", title: "합계가 맞는지 보기", ask: "선택한 표의 합계와 숫자가 맞는지 계산해 봐 줘. 고치지는 말고 어긋난 곳만 알려 줘.", edits: false),
                AssistIdea(icon: "tablecells", title: "표 보기 좋게 다듬기", ask: "선택한 표를 읽기 쉽게 다듬어 줘. 숫자는 오른쪽, 제목 줄은 가운데로 맞추고 내용은 그대로 둬."),
                AssistIdea(icon: "text.alignleft", title: "표를 글로 풀어 쓰기", ask: "선택한 표의 내용을 두세 문장으로 설명해 줘. 문서는 고치지 마.", edits: false),
            ]
        case .none: [
                AssistIdea(icon: "text.alignleft", title: "문서를 짧게 요약하기", ask: "이 문서의 핵심을 다섯 줄 안으로 요약해 줘. 문서는 고치지 마.", edits: false),
                AssistIdea(icon: "checkmark.circle", title: "맞춤법과 띄어쓰기 고치기", ask: "문서 전체의 맞춤법과 띄어쓰기를 고쳐 줘. 다른 것은 바꾸지 마."),
                AssistIdea(icon: "number", title: "날짜와 숫자 어긋난 곳 찾기", ask: "문서 안에서 서로 맞지 않는 날짜, 금액, 숫자를 찾아 줘. 고치지는 마.", edits: false),
                AssistIdea(icon: "textformat", title: "제목 모양 가지런히 맞추기", ask: "같은 단계의 제목들이 서로 다른 모양이면 가장 많이 쓰인 모양으로 맞춰 줘."),
            ]
        }
        return Array(((hasBlanks ? [fill] : []) + (canEdit && focus == .text ? own.filter { $0.title != "쉽게 풀어 설명하기" } : own)).filter { canEdit || !$0.edits }.prefix(4))
    }
}
