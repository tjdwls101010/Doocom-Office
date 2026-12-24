import CDoocom
import CoreGraphics
import Foundation

/// 문서에게 묻는 것. 엔진이 아직 모르는 물음이면 `nil`이고, 화면은 그 기능을 끈 채 이유를 보인다.
extension EngineSession {
    private func ask<T: Decodable>(_ name: String, _ params: [String: JSONValue] = [:], as type: T.Type = T.self) -> T? {
        let answer = JSONValue(parsing: takeString(doocom_query(raw, name, JSONValue.object(params).text)) ?? "")
        return answer["error"] == nil ? answer.decoded(type) : nil
    }

    public var place: Place? { ask("place") }
    public var context: SelectionContext? { ask("context") }
    public var summary: Summary? { ask("summary") }
    public var outline: [OutlineEntry]? { ask("outline") }
    public var styles: [StyleInfo]? { ask("styles") }

    public func paper(ofPage page: Int) -> Paper? { ask("paper", ["page": .number(Double(page))]) }
    public func geometry(ofPage page: Int) -> PageGeometry? { ask("geometry", ["page": .number(Double(page))]) }

    /// 고른 곳의 지금 값. 열쇠는 `command`의 인자와 같다.
    public func properties(of command: String) -> Properties? {
        ask("properties", ["command": .string(command)], as: JSONValue.self)?.object.map(Properties.init)
    }

    public func find(_ params: [String: JSONValue]) -> [Match]? { ask("find", params) }

    /// 고른 것을 클립보드에 올릴 꼴로
    public var clipboard: ClipboardContent? { ask("clipboard") }

    /// `from`부터 문단 `limit`개. `query`가 있으면 그 말이 든 문단만 준다.
    public func paragraphs(from: String? = nil, limit: Int? = nil, query: String? = nil) -> [TextParagraph] {
        struct Part: Decodable { let paragraphs: [TextParagraph] }
        var params: [String: JSONValue] = [:]
        params["from"] = from.map(JSONValue.string)
        params["limit"] = limit.map { .number(Double($0)) }
        params["query"] = query.map(JSONValue.string)
        return ask("text", params, as: Part.self)?.paragraphs ?? []
    }

    /// 두 주소 사이를 덮는 네모들
    public func areas(from: String, to: String) -> [PagePlace] {
        struct Area: Decodable { let page: Int; let x, y, width, height: Double }
        let areas = ask("areas", ["from": .string(from), "to": .string(to)], as: [Area].self) ?? []
        return areas.map { PagePlace(page: $0.page, rect: CGRect(x: $0.x, y: $0.y, width: $0.width, height: $0.height)) }
    }

    public func select(from: String, to: String) throws { try check(doocom_select(raw, from, to)) }

    /// 저장할 때 걸 암호. `nil`이면 푼다.
    public func setPassword(_ password: String?) throws { try check(doocom_set_password(raw, password)) }

    public func exportPDF(to url: URL) throws { try check(doocom_export_pdf(raw, url.path)) }
}
