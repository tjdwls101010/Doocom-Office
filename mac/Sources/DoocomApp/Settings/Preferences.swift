import DoocomKit
import Foundation

/// 사용자가 정한 것. 앱이 시작할 때 하나를 만들어 나눠 쓴다.
@MainActor
final class Preferences {
    static let changed = Notification.Name("PreferencesChanged")

    /// 시험은 `nil`을 넣어 이 Mac의 설정을 건드리지 않는다.
    private let store: UserDefaults?

    init(store: UserDefaults?) {
        self.store = store
        let layout = store?.string(forKey: "layout").flatMap(ChromeLayout.init) ?? .ribbon
        let flag = { (key: String, usual: Bool) in store?.object(forKey: key) as? Bool ?? usual }
        view = ViewOptions(
            layout: layout, ribbonOpen: flag("ribbonOpen", true), sidebar: flag("sidebar", true), inspector: flag("inspector", layout == .compact),
            ruler: flag("ruler", true), spelling: flag("spelling", true)
        )
        let saved = store?.dictionary(forKey: "shortcuts") as? [String: [String]] ?? [:]
        shortcuts = Dictionary(uniqueKeysWithValues: saved.map { (CommandID($0), $1) })
        newDocumentFormat = store?.string(forKey: "newDocumentFormat") ?? "hwpx"
        zoom = store?.object(forKey: "zoom") as? Double ?? 1.25
    }

    /// 새로 여는 창이 따르는 모습. 창에서 바꾸면 다음 창도 그렇게 열린다.
    var view: ViewOptions {
        didSet {
            guard view != oldValue else { return }
            save(["layout": view.layout.rawValue, "ribbonOpen": view.ribbonOpen, "sidebar": view.sidebar, "inspector": view.inspector, "ruler": view.ruler, "spelling": view.spelling])
        }
    }

    /// 기본값에서 바꾼 단축키. 빈 목록이면 끈 것이다.
    var shortcuts: [CommandID: [String]] {
        didSet {
            guard shortcuts != oldValue else { return }
            save(["shortcuts": Dictionary(uniqueKeysWithValues: shortcuts.map { ($0.name, $1) })])
        }
    }

    var newDocumentFormat: String { didSet { save(["newDocumentFormat": newDocumentFormat]) } }
    var zoom: Double { didSet { save(["zoom": zoom]) } }

    var keymap: Keymap { Keymap(overrides: shortcuts) }

    private func save(_ values: [String: Any]) {
        for (key, value) in values { store?.set(value, forKey: key) }
        NotificationCenter.default.post(name: Self.changed, object: self)
    }
}
