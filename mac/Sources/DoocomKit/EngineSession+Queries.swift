import CDoocom
import CoreGraphics
import Foundation

/// 문서에게 묻는 것. 문서를 바꾸지 않는다.
extension EngineSession {
    private func ask(_ name: String, _ params: JSONValue = [:]) throws -> JSONValue {
        let answer = JSONValue(parsing: takeString(doocom_query(raw, name, params.text)) ?? "")
        if let reason = answer["error"]?.string { throw EngineError(reason: reason) }
        return answer
    }

    func ask<T: Decodable>(_ name: String, _ params: JSONValue = [:], as type: T.Type = T.self) -> T? { (try? ask(name, params))?.decoded(type) }

    /// 아직 확인하지 않은 AI의 고침들
    public var review: ReviewReport? { ask("review") }
    /// 견주고 있는 때와 달라진 곳들. 견주지 않거나 모양을 입혀 보는 중이면 없다.
    public var comparison: Comparison? { ask("comparison") }
    /// 쓰는 일의 어디쯤인 문서인가
    public var stage: DocumentStage { ask("stage") ?? .written }
    /// 고른 것이 걸친 문단들의 주소. 고른 것이 없으면 비어 있다.
    public var chosenParagraphs: [String] { ask("chosen") ?? [] }
    public var place: Place? { ask("place") }
    public var context: SelectionContext? { ask("context") }
    public var summary: Summary? { ask("summary") }
    public var statistics: Statistics? { ask("statistics") }
    /// 글을 고르지 않았으면 `nil`이다.
    public var selectionCount: SelectionCount? { ask("selection_count") }
    public var outline: [OutlineEntry] { ask("outline") ?? [] }
    /// 칠 때마다 묻지만 거의 바뀌지 않는다. 엔진의 답이 앞의 것과 같은 글이면 풀어 둔 것을 그대로 주므로, 문서가 어떻게 바뀌어도 낡지 않는다.
    public var styles: [StyleInfo] {
        let answer = takeString(doocom_query(raw, "styles", nil)) ?? ""
        if answer != knownStyles.answer { knownStyles = (answer, JSONValue(parsing: answer).decoded([StyleInfo].self) ?? []) }
        return knownStyles.styles
    }

    public var column: TextColumn? { ask("column") }
    public func paper(ofPage page: Int) -> Paper? { ask("paper", ["page": .number(Double(page))]) }
    public func geometry(ofPage page: Int) -> PageGeometry? { ask("geometry", ["page": .number(Double(page))]) }

    /// 고른 곳의 글자·문단 모양과 스타일. 커서가 움직일 때마다 물어도 된다.
    public var formats: SelectedFormats? {
        guard let own = try? ask("formats") else { return nil }
        let mixed = { (key: String) in Set(own[key]?.array?.compactMap(\.string) ?? []) }
        return SelectedFormats(
            char: Properties(own["char"] ?? [:], mixed: mixed("char_mixed")), para: Properties(own["para"] ?? [:], mixed: mixed("para_mixed")),
            style: own["style"]?.string, list: own["list"]?["kind"]?.string
        )
    }

    /// 명령의 인자에 고른 곳의 지금 값을 채운 것. 하나로 답할 수 없는 곳이면 까닭을 던진다.
    public func properties(of command: String) throws -> Properties {
        let answer = try ask("properties", ["command": .string(command)])
        return Properties(answer["params"] ?? [:], mixed: Set(answer["mixed"]?.array?.compactMap(\.string) ?? []), details: answer["details"])
    }

    /// 문서의 글이 쓰는 글꼴 가운데 이 Mac에 없는 것. 문서에 나오는 차례다. 문서를 처음부터 보므로 긴 문서에서는 칠 때마다 묻지 않는다.
    public var missingFonts: [MissingFont] { ask("missing_fonts") ?? [] }

    /// 문서의 글꼴 `name`으로 적힌 글을 이 Mac에서 그리는 글꼴. 그릴 것이 없으면 `nil`이다.
    public func drawnFont(_ name: String, for text: String, bold: Bool) -> DrawnFont? { ask("drawn_font", ["name": .string(name), "text": .string(text), "bold": .bool(bold)]) }

    /// 각주(`footnote`)와 미주(`endnote`)의 `note.format` 인자
    public func noteProperties(_ kind: String) throws -> Properties { Properties(try ask("notes")[kind] ?? [:]) }

    /// `query`의 꼴은 `text.replace`의 `find`와 같다. 정규식이 틀렸으면 까닭을 던진다.
    public func find(_ query: JSONValue) throws -> [Match] { try ask("find", ["find": query]).decoded([Match].self) ?? [] }

    /// 앞의 `limit`개만 자세히 답하고, 모두 몇 곳이고 지금 고른 것이 몇 번째인지는 센다.
    public func matches(_ query: JSONValue, limit: Int) throws -> Matches { try ask("matches", ["find": query, "limit": .number(Double(limit))]).decoded(Matches.self) ?? Matches() }

    /// 커서 뒤(`backward`면 앞)의 첫 것을 고른다. 끝까지 없으면 처음부터 다시 찾는다. 하나도 없으면 거짓이다.
    public func findNext(_ query: JSONValue, backward: Bool = false) throws -> Bool {
        var found = false
        try check(doocom_find_next(raw, query.text, backward, &found))
        return found
    }

    /// 커서를 품은 가장 안쪽의 필드. 개체를 골랐으면 그 개체에 건 링크다.
    public var field: FieldEntry? { ask("field") }

    /// 문서의 모든 필드
    public var fields: [FieldEntry] { fields([:]) }

    private func fields(_ params: JSONValue) -> [FieldEntry] {
        struct Part: Decodable { let fields: [FieldEntry] }
        return ask("fields", params, as: Part.self)?.fields ?? []
    }

    /// 표의 줄 수와 칸 수
    public func size(ofTable table: String) -> (rows: Int, columns: Int)? {
        guard let own = try? ask("object", ["object": .string(table)])["table"], let rows = own["rows"]?.number, let columns = own["columns"]?.number else { return nil }
        return (Int(rows), Int(columns))
    }

    /// 글자처럼 취급하는 개체인가
    public func flowsWithText(_ object: String) -> Bool { (try? ask("object", ["object": .string(object)]))?["format"]?["as_character"]?.bool ?? false }

    /// 고른 것을 클립보드에 올릴 꼴로. 고른 것이 없으면 `nil`이다.
    public var clipboard: ClipboardContent? { ask("copy") }

    /// 문서의 모든 문단. 표 칸과 글상자 안의 것도 든다.
    public var paragraphs: [TextParagraph] {
        struct Part: Decodable { let paragraphs: [TextParagraph] }
        return ask("text", as: Part.self)?.paragraphs ?? []
    }

    /// 그 문단부터 문서의 차례로 `limit`개까지. 긴 문서에서 한 곳만 볼 때 쓴다.
    public func paragraphs(from address: String, limit: Int) -> [TextParagraph] {
        struct Part: Decodable { let paragraphs: [TextParagraph] }
        return ask("text", ["from": .string(address), "limit": .number(Double(limit))], as: Part.self)?.paragraphs ?? []
    }

    /// 그 쪽들에 줄이 놓인 문단. 문서가 길어도 그 쪽들만 보므로, 스크롤을 멈출 때마다 물어도 된다. 고치는 중인 머리말의 문단도 든다.
    public func paragraphs(onPages pages: ClosedRange<Int>) -> [TextParagraph] { ask("text_on", ["pages": [.number(Double(pages.lowerBound)), .number(Double(pages.upperBound))]]) ?? [] }

    /// 이 쪽(0부터)에 실제로 쓰이는 머리말과 꼬리말. 앞쪽의 문단에 달린 것도 든다. 본문 문단 `address`에 달렸지만 보이지 않는 것이 뒤에 온다.
    public func runningTexts(onPage page: Int, at address: String) -> [RunningText] { ask("running", ["page": .number(Double(page)), "at": .string(address)]) ?? [] }

    /// 쪽마다 실제로 찍히는 쪽 번호. 없거나 감춘 쪽은 `nil`이다.
    public var printedNumbers: [String?] { ask("printed_numbers") ?? [] }

    /// 여백에 보일 본문 줄의 번호
    public func lineNumbers(onPage page: Int) -> [NumberedLine] { ask("line_numbers", ["page": .number(Double(page))]) ?? [] }

    /// 화면에만 보일 조판 부호와 투명 선의 자리
    public func marks(onPage page: Int) -> PageMarks? { ask("marks", ["page": .number(Double(page))]) }

    /// 이 점에서 가장 가까운 글자 사이. 커서는 그대로다.
    public func gap(onPage page: Int, at point: CGPoint) -> TextGap? { ask("gap", ["page": .number(Double(page)), "x": .number(point.x), "y": .number(point.y)]) }

    /// `at`이 범위의 바깥인가. 두 끝은 안이다.
    public func isOutside(_ at: String, from: String, to: String) -> Bool { ask("outside", ["at": .string(at), "from": .string(from), "to": .string(to)]) ?? false }

    /// 이 점 바로 아래의 글자와 링크. 커서를 옮기지 않는다. 글자도 링크가 걸린 개체도 없으면 `nil`이다.
    public func under(onPage page: Int, at point: CGPoint) -> Under? { ask("under", ["page": .number(Double(page)), "x": .number(point.x), "y": .number(point.y)]) }

    /// 이 점을 누르면 골라지는 개체의 주소. `selectObject`와 같은 답이고, 아무것도 바꾸지 않는다.
    public func pickable(onPage page: Int, at point: CGPoint) -> String? { ask("pickable", ["page": .number(Double(page)), "x": .number(point.x), "y": .number(point.y)]) }

    /// 글 뒤에 깔린 개체의 이 점을 글이 덮고 있는가
    public func isText(over object: String, onPage page: Int, at point: CGPoint) -> Bool { ask("text_over", ["object": .string(object), "page": .number(Double(page)), "x": .number(point.x), "y": .number(point.y)]) ?? false }

    /// 두 주소 사이를 덮는 네모들
    public func areas(from: String, to: String) -> [PagePlace] {
        places("areas", ["from": .string(from), "to": .string(to)])
    }

    /// 방금 되돌리거나 다시 실행해서 바뀐 글과 표와 그림이 놓인 네모들. 보고 있는 쪽들(`pages`)에 있으면 그것만, 없으면 갈 만한 한 쪽의 것이다. 바뀐 글이 없거나(용지, 암호) 그 뒤에 문서를 고쳤으면 비어 있다.
    public func touched(near pages: ClosedRange<Int>) -> [PagePlace] { places("touched", ["pages": [.number(Double(pages.lowerBound)), .number(Double(pages.upperBound))]]) }

    private func places(_ name: String, _ params: JSONValue = [:]) -> [PagePlace] {
        struct Area: Decodable { let page: Int; let x, y, width, height: Double }
        let areas = ask(name, params, as: [Area].self) ?? []
        return areas.map { PagePlace(page: $0.page, rect: CGRect(x: $0.x, y: $0.y, width: $0.width, height: $0.height)) }
    }

    public func select(from: String, to: String) throws { try check(doocom_select(raw, from, to)) }

    /// 두 범위를 함께 덮게 고른다. 커서는 `now`의 바깥쪽 끝에 있다.
    public func select(from first: (from: String, to: String), through now: (from: String, to: String)) throws { try check(doocom_select_both(raw, first.from, first.to, now.from, now.to)) }

    /// 머리말·꼬리말·바탕쪽을 고치는 중이면 그 글이 이 쪽에서 차지한 자리
    public func repeated(onPage page: Int) -> RepeatedText? { ask("repeated", ["page": .number(Double(page))]) }

    /// 머리말을 고치는 중인데 그 글이 어느 쪽에도 보이지 않는가. 감추었거나 놓일 쪽이 없어졌을 때다.
    public var isRepeatedHidden: Bool { (try? ask("repeated", ["page": 0]))?["hidden"] == true }

    /// 저장할 때 걸 암호. `nil`이면 푼다.
    public func setPassword(_ password: String?) throws { try check(doocom_set_password(raw, password)) }

    public func exportPDF(to url: URL) throws { try check(doocom_export_pdf(raw, url.path)) }
}
