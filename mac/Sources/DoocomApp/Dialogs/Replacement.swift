import DoocomKit

/// 찾아 바꾸기가 할 일. 사이드바의 찾기와 모양까지 고르는 창이 같은 규칙을 쓴다.
@MainActor
struct Replacement {
    /// `text.replace`의 `find`와 같은 꼴
    var find: JSONValue
    /// 바꿀 말
    var text = ""
    /// 바꿀 모양
    var set: JSONValue?
    /// 고른 곳에서만
    var isInSelection = false

    /// 바꿀 말도 모양도 없으면 찾은 말을 지우는 것이다.
    var erases: Bool { text.isEmpty && set == nil }

    /// 찾을 것이 있는가. 아직 적지 않았으면 단추의 이름이 지우겠다고 하지 않는다.
    var isReady: Bool { find["text"]?.string?.isEmpty == false || find["char"] != nil }

    var titles: (every: String, one: String) { erases && isReady ? ("모두 지우기", "지우고 다음") : ("모두 바꾸기", "바꾸고 다음") }

    /// 찾은 것을 모두 바꾸고, 몇 곳인지 말한다.
    func all(in owner: DocumentWindowController) throws -> String? {
        var params = try arguments()
        // 조합 중인 글자를 엔진만 확정하면 입력기가 이어서 고른 자리에 친다.
        owner.pageView.finishComposing()
        if isInSelection, let context = owner.session.context, context.selected.kind == .cells, let table = context.table, let cells = context.selected.cells {
            (params["table"], params["cells"]) = (.string(table), .string(cells))
        } else if isInSelection {
            guard owner.session.hasSelection, let place = owner.session.place else { throw DialogProblem("먼저 본문에서 바꿀 부분을 선택하세요") }
            (params["from"], params["to"]) = (.string(place.from), .string(place.to))
        }
        return try owner.runThrowing(EngineCall(.textReplace, with: params))
    }

    /// 지금 고른 것이 찾은 곳이면 바꾸고, 다음 것으로 간다. 아니면 먼저 찾아 보여 준다.
    func one(in owner: DocumentWindowController) throws -> String? {
        try refuseInSelection()
        owner.pageView.finishComposing()
        let params = try arguments()
        let isFound = try owner.session.matches(find, limit: 0).here != nil
        if isFound, let place = owner.session.place { try owner.runThrowing(EngineCall(.textReplace, with: params.merging(["from": .string(place.from), "to": .string(place.to)]) { $1 })) }
        do { try next(in: owner) } catch let problem as DialogProblem {
            guard isFound else { throw problem }
            return "마지막 곳까지 \(erases ? "지웠습니다" : "바꿨습니다")"
        }
        return nil
    }

    /// 커서 뒤의 첫 것으로 간다. 뒤에 없으면 처음으로 돌아간다.
    func next(in owner: DocumentWindowController) throws {
        try refuseInSelection()
        try check()
        owner.pageView.finishComposing()
        guard try owner.session.findNext(find) else { throw DialogProblem("일치하는 항목이 없습니다") }
        owner.pageView.refresh()
    }

    /// 하나씩 찾으면 고른 것이 찾은 곳으로 옮겨 가므로 어디까지가 고른 곳인지 보이지 않는다. 말없이 밖을 바꾸는 대신 까닭을 말한다.
    private func refuseInSelection() throws {
        if isInSelection { throw DialogProblem("“선택 부분에서만”은 모두 바꾸기에 적용됩니다. 하나씩 찾으려면 끄세요") }
    }

    private func check() throws { if !isReady { throw DialogProblem("찾을 말을 입력하거나 모양을 지정하세요") } }

    /// 바꿀 말의 칸이 비었으면 글은 두고 모양만 바꾼다. 쳤다가 지운 빈칸도 같다.
    private func arguments() throws -> [String: JSONValue] {
        try check()
        var params = ["find": find]
        params["set"] = set
        params["replace"] = !text.isEmpty || erases ? .string(text) : nil
        return params
    }
}
