import DoocomKit

/// 대화상자가 고치고 있는 값들. 엔진이 준 지금 값에서 시작하고, 사용자가 손댄 것만 명령의 인자가 된다.
@MainActor
final class FormModel {
    /// 이 대화상자가 부를 명령마다의 값
    private(set) var values: [EngineName: Properties]
    private(set) var changed: [EngineName: Set<String>] = [:]
    let state: DocumentState
    private var watchers: [() -> Void] = []

    init(state: DocumentState, values: [EngineName: Properties] = [:]) { (self.state, self.values) = (state, values) }

    func scope(_ command: EngineName) -> FormScope { FormScope(model: self, command: command) }

    fileprivate func set(_ command: EngineName, _ key: String, _ value: JSONValue) {
        guard values[command]?.values[key] != value else { return }
        values[command, default: Properties()].values[key] = value
        changed[command, default: []].insert(key)
        notify()
    }

    /// 모든 칸과 미리보기를 다시 그린다.
    func notify() { watchers.forEach { $0() } }

    /// 정해 둔 처음 값. 사용자가 고른 것이 아니어도 함께 보낸다(새로 만드는 대화상자).
    func start(_ command: EngineName, _ usual: [String: JSONValue]) {
        for (key, value) in usual where values[command]?.values[key] == nil {
            values[command, default: Properties()].values[key] = value
            changed[command, default: []].insert(key)
        }
    }

    func watch(_ watcher: @escaping () -> Void) {
        watchers.append(watcher)
        watcher()
    }

    /// 손댄 명령과 그 인자들
    var calls: [(EngineName, [String: JSONValue])] {
        changed.sorted { $0.key.rawValue < $1.key.rawValue }.compactMap { command, keys in
            let own = values[command]?.values.filter { keys.contains($0.key) && $0.value != .null } ?? [:]
            return own.isEmpty ? nil : (command, own)
        }
    }
}

/// 명령 하나의 값만 보는 창구
@MainActor
struct FormScope {
    let model: FormModel
    let command: EngineName

    var values: Properties { model.values[command] ?? Properties() }
    func set(_ key: String, _ value: JSONValue) { model.set(command, key, value) }

    func number(_ key: String, _ usual: Double = 0) -> Double { values.number(key) ?? usual }
    func string(_ key: String, _ usual: String = "") -> String { values.string(key) ?? usual }
    func bool(_ key: String) -> Bool { values.bool(key) ?? false }

    // MARK: 언어마다 다를 수 있는 값

    static let languages: [(key: String, name: String)] = [
        ("all", "대표(모든 언어)"), ("hangul", "한글"), ("latin", "영문"), ("hanja", "한자"), ("japanese", "일어"), ("other", "외국어"), ("symbol", "기호"), ("user", "사용자"),
    ]

    func value(_ key: String, language: String) -> JSONValue? {
        guard let own = values.values[key] else { return nil }
        guard case .object(let each) = own else { return own }
        // 대표는 언어마다 다르면 섞인 것이다.
        return language == "all" ? .null : each[language] ?? .null
    }

    func set(_ key: String, _ value: JSONValue, language: String) {
        guard language != "all" else { return set(key, value) }
        var each = values.values[key]?.object ?? [:]
        // 모든 언어가 같던 값에서 하나만 바꾸면 나머지는 그대로 적어 준다.
        if each.isEmpty, let common = values.values[key], common != .null { for own in Self.languages.dropFirst() { each[own.key] = common } }
        each[language] = value
        set(key, .object(each))
    }
}
