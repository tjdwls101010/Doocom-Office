import DoocomKit

/// AI 하나에서 고를 수 있는 모델과 추론 강도, 그리고 지금 실제로 보낼 것. 설정, AI 메뉴, 요청하는 칸, 첫 요청과 다시 하기가 모두 이것을 본다. 저마다 셈하면 화면이 말한 것과 보낸 것이 갈린다.
struct ModelChoices: Equatable {
    /// 저절로 정했을 때 답할 모델까지 말한다: '기본값(Sonnet 5.6)'
    let usual: String
    let models: [AssistModel]
    /// 도구가 옛 것으로 묶어 둔 모델들
    let older: [AssistModel]
    /// 고른 모델의 이름표. 저절로 정했으면 `nil`이다.
    let chosen: String?
    /// 지금 답할 모델. 목록을 모르고 고른 것도 없으면 `nil`이다.
    let current: AssistModel?
    /// 지금 모델에서 고를 수 있는 추론 강도. 낮은 것부터다. 비어 있으면 그 모델은 받지 않는다.
    let efforts: [String]
    /// 지금 모델이 실제로 쓸 추론 강도
    let effort: String?
    /// 도구에 줄 모델과 노력 수준
    let sent: Sent
    /// 고를 것을 모르는 까닭. 앞서 받은 목록이 있으면 그것을 보이고 말하지 않는다.
    let trouble: String?

    struct Sent: Equatable {
        var model: String?
        var effort: String?
    }

    static let oldGroup = "이전 모델"

    /// `chosen`과 `wanted`는 고른 모델과 추론 강도, `known`은 마지막으로 받은 목록, `isAsking`은 지금 묻고 있는가다.
    init(_ agent: AssistAgent, chosen own: String?, wanted: String?, known: [AssistModel], isAsking: Bool) {
        usual = known.first(where: \.isUsual).map { "기본값(\($0.name))" } ?? "기본값"
        // 0.4.0까지 Gemini는 강도까지 든 이름표(`gemini-4-hydrogen-low`)를 골랐다.
        let found = Self.find(own, in: known)
        chosen = found?.id ?? own
        var all = known.filter { !$0.isGone || $0.id == found?.id }
        // 목록에 없어도 고른 것은 바꾸지 않는다. 아직 묻지 못했으면 없어졌는지도 모른다.
        let missing = own.flatMap { found == nil ? AssistModel(id: $0, name: $0, isGone: !known.isEmpty) : nil }
        if let missing { all.insert(missing, at: 0) }
        (models, older) = (all.filter { !$0.isOlder }, all.filter(\.isOlder))
        trouble = !known.isEmpty ? nil : isAsking ? "모델 목록을 가져오는 중입니다" : "모델 목록을 가져올 수 없습니다"
        current = own == nil ? known.first(where: \.isUsual) : found ?? missing

        let given = own ?? agent.model
        let level = wanted ?? current?.efforts.first { $0.model != nil && $0.model == given }?.level ?? agent.effort
        guard let model = current, missing == nil else {
            // 목록을 모르면 고른 것을 그대로 보낸다. 목록에 없는 모델에는 받는지 모르는 강도를 주지 않는다.
            let kept = known.isEmpty ? level : nil
            (efforts, effort, sent) = (kept.map { [$0] } ?? [], kept, Sent(model: given, effort: kept))
            return
        }
        efforts = model.efforts.map(\.level)
        // 강도가 모델의 이름에 든 도구에는 그 이름만 준다. 강도를 정하지 못했으면 부를 이름이 없으므로 가장 낮은 것이다.
        let fitted = Self.fit(level, to: efforts) ?? model.efforts.first { $0.model != nil }?.level
        effort = fitted
        let label = model.efforts.first { $0.level == fitted }?.model
        sent = label.map { Sent(model: $0) } ?? Sent(model: found?.id ?? agent.model, effort: fitted)
    }

    static func title(_ model: AssistModel) -> String { model.isGone ? "\(model.name) · 사용할 수 없음" : model.name }

    /// 이 이름표의 모델. 강도까지 든 이름표여도 찾는다.
    private static func find(_ id: String?, in known: [AssistModel]) -> AssistModel? { id.flatMap { id in known.first { $0.id == id } ?? known.first { $0.efforts.contains { $0.model == id } } } }

    /// 0.4.0에서 고른, 강도까지 든 이름표를 모델과 강도로 푼 것. 그대로 두면 같은 모델을 다시 고를 때 강도를 잃는다.
    static func split(_ chosen: String?, in known: [AssistModel]) -> (model: String, effort: String)? {
        guard let model = find(chosen, in: known), model.id != chosen, let own = model.efforts.first(where: { $0.model == chosen }) else { return nil }
        return (model.id, own.level)
    }

    /// 새로 받은 목록. 고른 모델이 빠졌으면 이름을 잊지 않게 남겨 둔다.
    static func merge(_ new: [AssistModel], into old: [AssistModel], chosen: String?) -> [AssistModel] {
        guard var gone = find(chosen, in: old), find(chosen, in: new) == nil else { return new }
        (gone.isGone, gone.isUsual) = (true, false)
        return new + [gone]
    }

    // MARK: 추론 강도

    private static let names = [("none", "없음"), ("minimal", "아주 낮음"), ("low", "낮음"), ("medium", "보통"), ("high", "높음"), ("xhigh", "매우 높음"), ("max", "최대")]

    /// 화면에 보일 이름. 모르는 새 값은 온 그대로다.
    static func name(ofEffort level: String) -> String { names.first { $0.0 == level }?.1 ?? level }

    /// 고른 강도가 이 모델에 없으면 그보다 낮은 것 가운데 가장 높은 것, 그것도 없으면 가장 낮은 것. 차례를 모르는 값이면 정하지 않는다.
    static func fit(_ level: String?, to efforts: [String]) -> String? {
        guard let level, !efforts.contains(level) else { return level }
        let order = names.map(\.0)
        guard let wanted = order.firstIndex(of: level) else { return nil }
        let known = efforts.compactMap { own in order.firstIndex(of: own).map { (own, $0) } }
        return (known.filter { $0.1 < wanted }.max { $0.1 < $1.1 } ?? known.min { $0.1 < $1.1 })?.0
    }
}
