import DesignSystem
import DoocomKit
import Foundation

/// 대화상자의 칸이 읽고 쓰는 값들의 자리
enum FormSource: Hashable {
    /// 명령 하나의 인자. 처음 값은 엔진의 `properties`가 준다.
    case engine(EngineName)
    case footnotes, endnotes
    /// 화면만 쓰는 값(무엇에 할지, 암호)
    case local

    var command: EngineName? {
        switch self {
        case .engine(let own): own
        case .footnotes, .endnotes: .noteFormat
        case .local: nil
        }
    }
}

/// 대화상자가 고치고 있는 값들. 엔진이 준 지금 값에서 시작하고, 사용자가 손댄 것이 명령의 인자가 된다.
@MainActor
final class FormModel {
    private struct Form {
        /// 엔진이 준 그대로. 손댄 값이 이것과 같아지면 손대지 않은 것으로 본다.
        let given: Properties
        var now: Properties
        var changed: Set<String> = []
    }

    /// 어디에 하는 일인지를 말하는 인자들. 값을 손대지 않아도 늘 함께 보낸다.
    private static let places: Set<String> = ["from", "to", "at", "table", "cells", "object", "field", "kind"]

    let state: DocumentState
    let fonts: FontCatalog
    /// 지금 보이는 탭
    var tab = 0
    /// 고르는 값이 바로 문서에 보이는가. 그러면 치던 수도 잠깐 쉬면 보낸다.
    var isLive = false
    /// 칸 안의 단추가 대화상자의 단추를 대신 누른다. 확인이거나 `extras`의 몇 번째다.
    enum Press { case confirm, extra(Int) }
    var press: (Press) -> Void = { _ in }
    private var forms: [FormSource: Form] = [:]
    /// 손댄 차례. 명령도 이 차례로 부른다.
    private var order: [FormSource] = []
    private var watchers: [() -> Void] = []
    /// 받지 못한 값이나 하지 못한 일의 까닭. 확인할 때 이것이 있으면 닫지 않고, 무엇이든 고치면 지운다.
    private(set) var problem: String?
    /// 방금 한 일의 결과. 까닭과 같은 자리에 보이고, 무엇이든 고치면 지운다.
    private(set) var note: String?
    var onMessage: () -> Void = {}

    init(state: DocumentState, fonts: FontCatalog) { (self.state, self.fonts) = (state, fonts) }

    func scope(_ source: FormSource) -> FormScope { FormScope(model: self, source: source) }

    /// 엔진이 준 지금 값을 채운다.
    func fill(_ source: FormSource, _ given: Properties) { forms[source] = Form(given: given, now: given) }

    /// 새로 만드는 대화상자의 처음 값. 사용자가 고른 것이 아니어도 함께 보낸다.
    func start(_ source: FormSource, _ usual: [String: JSONValue]) { for (path, value) in usual { write(source, path, value) } }

    func properties(_ source: FormSource) -> Properties { forms[source]?.now ?? Properties() }

    fileprivate func write(_ source: FormSource, _ path: String, _ value: JSONValue) {
        var form = forms[source] ?? Form(given: Properties(), now: Properties())
        form.now.params.set(path, value)
        form.now.mixed = form.now.mixed.filter { !Properties(mixed: [$0]).isMixed(path) }
        // 묶음을 통째로 바꾸면 그 안에서 따로 바꾼 것은 묶음에 들어 있다.
        form.changed = form.changed.filter { !$0.hasPrefix(path + ".") }
        if form.given[path] == value, !form.given.isMixed(path) { form.changed.remove(path) } else if !form.changed.contains(where: { path.hasPrefix($0 + ".") }) { form.changed.insert(path) }
        forms[source] = form
        order.removeAll { $0 == source }
        order.append(source)
    }

    fileprivate func set(_ source: FormSource, _ path: String, _ value: JSONValue) {
        tell(nil)
        guard properties(source)[path] != value else { return }
        write(source, path, value)
        notify()
    }

    /// 보이는 값만 바꾼다. 다른 칸을 바꾼 결과로 엔진이 함께 바꿀 값이라 보내지 않는다.
    fileprivate func show(_ source: FormSource, _ path: String, _ value: JSONValue) {
        forms[source]?.now.params.set(path, value)
        notify()
    }

    /// 까닭을 보인다. `nil`이면 앞의 것을 지운다.
    func tell(_ reason: String?) {
        guard problem != reason || note != nil else { return }
        (problem, note) = (reason, nil)
        onMessage()
    }

    func note(_ text: String?) {
        guard note != text || problem != nil else { return }
        (problem, note) = (nil, text)
        onMessage()
    }

    /// 모든 칸과 미리보기를 다시 그린다.
    func notify() { watchers.forEach { $0() } }

    func watch(_ watcher: @escaping () -> Void) {
        watchers.append(watcher)
        watcher()
    }

    /// 엔진이 준 그대로의 지금 값
    func given(_ source: FormSource) -> Properties { forms[source]?.given ?? Properties() }
    /// 손댄 값들의 길
    func changed(_ source: FormSource) -> Set<String> { forms[source]?.changed ?? [] }

    /// 이 명령에 보낼 인자: 자리와 손댄 값, 그리고 적지 않으면 기본값이 되는 것들의 지금 값. 손댄 것이 없으면 `nil`이다.
    func arguments(_ source: FormSource) -> [String: JSONValue]? {
        guard let form = forms[source], !form.changed.isEmpty else { return nil }
        var out: JSONValue = .object((form.given.params.object ?? [:]).filter { Self.places.contains($0.key) })
        for path in form.changed.union(source.command?.wholes ?? []).sorted() { form.now[path].map { out.set(path, $0) } }
        return out.object
    }

    /// 손댄 명령과 그 인자들
    var steps: [EngineCall.Step] { order.compactMap { source in source.command.flatMap { command in arguments(source).map { (command, $0) } } } }
}

/// 한 자리의 값만 보는 창구
@MainActor
struct FormScope {
    let model: FormModel
    let source: FormSource

    var properties: Properties { model.properties(source) }
    subscript(path: String) -> JSONValue? { properties[path] }

    func set(_ path: String, _ value: JSONValue) { model.set(source, path, value) }
    func show(_ path: String, _ value: JSONValue) { model.show(source, path, value) }

    func number(_ path: String, _ usual: Double = 0) -> Double { self[path]?.number ?? usual }
    func points(_ path: String, _ usual: Double = 0) -> Double { self[path]?.length(in: .point) ?? usual }
    func string(_ path: String, _ usual: String = "") -> String { self[path]?.string ?? usual }
    func bool(_ path: String) -> Bool { self[path]?.bool ?? false }
    /// `"none"`이 아닌 것이 있는가
    func isOn(_ path: String) -> Bool { properties.check(path) == .on }

    // MARK: 언어마다 다를 수 있는 값

    nonisolated static let languages: [(key: String, name: String)] = [
        ("all", "대표(모든 언어)"), ("hangul", "한글"), ("latin", "영문"), ("hanja", "한자"), ("japanese", "일어"), ("other", "외국어"), ("symbol", "기호"), ("user", "사용자"),
    ]

    /// 대표는 모든 언어가 같을 때만 값이 있다.
    func value(_ path: String, language: String) -> JSONValue? {
        guard let each = self[path]?.object else { return self[path] }
        guard language == "all" else { return each[language] }
        let own = Self.languages.dropFirst().map { each[$0.key] }
        return own.allSatisfy { $0 == own[0] } ? own[0] : nil
    }

    func set(_ path: String, _ value: JSONValue, language: String) {
        guard language != "all" else { return set(path, value) }
        // 대표로 바꾼 뒤 한 언어만 다시 바꾸면, 나머지 언어에는 대표로 바꾼 값을 적어 준다.
        if let common = self[path], common.object == nil { set(path, .object(Dictionary(uniqueKeysWithValues: Self.languages.dropFirst().map { ($0.key, common) }))) }
        set(path + "." + language, value)
    }
}

extension FormScope {
    /// 대화상자의 수 칸은 모두 이것으로 만든다. 받지 못한 값의 까닭을 대화상자에 보이고, "2글자"를 고른 글자의 크기로 읽는다.
    func numberField(_ name: String, unit: MeasureUnit, range: ClosedRange<Double>, step: Double = 1, width: CGFloat = 92, usual: Double? = nil, change: @escaping @MainActor (Double) -> Void) -> NumberField {
        let own = NumberField(name, unit: unit, range: range, step: step, width: width, usual: usual, refusal: .tells { [weak model] reason in model?.tell(reason.map { "“\(name)”\($0)" }) }, change: change)
        (own.em, own.triesWhileTyping) = (model.state.em, model.isLive)
        return own
    }
}
