import DoocomKit

/// AI 하나에서 고를 수 있는 모델과, 지금 고른 것을 부를 말. 설정, AI 메뉴, 요청하는 칸이 모두 이것을 본다.
struct ModelChoices: Equatable {
    /// 저절로 정했을 때 답할 모델까지 말한다: '기본값(Sonnet 5.6)'
    let usual: String
    let models: [AssistModel]
    /// 도구가 옛 것으로 묶어 둔 모델들
    let older: [AssistModel]
    /// 고른 모델의 이름표. 저절로 정했으면 `nil`이다.
    let chosen: String?
    /// 고를 것을 모르는 까닭. 앞서 받은 목록이 있으면 그것을 보이고 말하지 않는다.
    let trouble: String?

    static let oldGroup = "이전 모델"

    /// `known`은 마지막으로 받은 목록, `isAsking`은 지금 묻고 있는가다.
    init(chosen: String?, known: [AssistModel], isAsking: Bool) {
        self.chosen = chosen
        usual = known.first(where: \.isUsual).map { "기본값(\($0.name))" } ?? "기본값"
        var all = known.filter { !$0.isGone || $0.id == chosen }
        // 목록에 없어도 고른 것은 바꾸지 않는다. 아직 묻지 못했으면 없어졌는지도 모른다.
        if let chosen, !all.contains(where: { $0.id == chosen }) { all.insert(AssistModel(id: chosen, name: chosen, isGone: !known.isEmpty), at: 0) }
        (models, older) = (all.filter { !$0.isOlder }, all.filter(\.isOlder))
        trouble = !known.isEmpty ? nil : isAsking ? "모델 목록을 받는 중입니다" : "모델 목록을 받지 못했습니다"
    }

    static func title(_ model: AssistModel) -> String { model.isGone ? "\(model.name) · 지금은 쓸 수 없음" : model.name }

    /// 지금 답할 모델. 목록을 모르고 고른 것도 없으면 말하지 않는다.
    static func current(chosen: String?, known: [AssistModel]) -> AssistModel? {
        guard let chosen else { return known.first(where: \.isUsual) }
        return known.first { $0.id == chosen } ?? AssistModel(id: chosen, name: chosen, isGone: !known.isEmpty)
    }

    /// 새로 받은 목록. 고른 모델이 빠졌으면 이름을 잊지 않게 남겨 둔다.
    static func merge(_ new: [AssistModel], into old: [AssistModel], chosen: String?) -> [AssistModel] {
        guard var gone = old.first(where: { $0.id == chosen }), !new.contains(where: { $0.id == chosen }) else { return new }
        gone.isGone = true
        gone.isUsual = false
        return new + [gone]
    }
}
