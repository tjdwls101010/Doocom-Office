import DesignSystem
import DoocomKit
import Foundation

/// 사용자가 정한 것. 앱이 시작할 때 하나를 만들어 나눠 쓴다.
@MainActor
final class Preferences {
    /// 열린 창이 모두 바로 따를 것이 바뀌었다. 새 창만 따르는 것(`view`, `zoom`)은 알리지 않는다: 한 창에서 사이드바를 여닫을 때 다른 창까지 바뀐다.
    static let changed = Notification.Name("PreferencesChanged")
    /// 단축키가 바뀌었다. 메뉴를 다시 만드는 일은 느려서 따로 알린다.
    static let shortcutsChanged = Notification.Name("PreferencesShortcutsChanged")

    /// 시험은 `nil`을 넣어 이 Mac의 설정을 건드리지 않는다.
    private let store: UserDefaults?

    init(store: UserDefaults?) {
        self.store = store
        let flag = { (key: String, usual: Bool) in store?.object(forKey: key) as? Bool ?? usual }
        view = ViewOptions(layout: store?.string(forKey: "layout").flatMap(ChromeLayout.init) ?? .ribbon, sidebar: flag("sidebar", true))
        (view.ribbonOpen, view.ruler, view.lineNumbers) = (flag("ribbonOpen", true), flag("ruler", true), flag("lineNumbers", false))
        (view.spread, view.paged) = (flag("spread", false), flag("paged", false))
        // 0.1.1까지는 구성을 가리지 않고 하나로 적었다. 그때 쓰던 구성의 것으로 본다.
        if let old = store?.object(forKey: "inspector") as? Bool { view.inspector = old }
        if let own = store?.stringArray(forKey: "inspectors") { view.inspectors = Set(own.compactMap(ChromeLayout.init)) }
        look = store?.string(forKey: "look").flatMap(Look.Style.init).map { Look.Choice($0, cover: (store?.object(forKey: "lookCover") as? Double).map { CGFloat($0) } ?? Look.usualCover) }
        icon = store?.string(forKey: "icon").flatMap(Logo.init) ?? .square
        iconTint = store?.string(forKey: "iconTint").flatMap(Logo.Tint.init)
        spelling = flag("spelling", true)
        updatesDaily = flag("updatesDaily", true)
        opensTabs = flag("opensTabs", true)
        hasSeenOpener = flag("openerSeen", false)
        assistIsOn = flag("assist", false)
        assistIsReady = flag("assistReady", false)
        assistAgent = store?.string(forKey: "assistAgent")
        assistMode = store?.string(forKey: "assistMode").flatMap(Assistant.Mode.init) ?? .review
        (assistModels, assistEfforts, assistPrograms) = (store?.dictionary(forKey: "assistModels") as? [String: String] ?? [:], store?.dictionary(forKey: "assistEfforts") as? [String: String] ?? [:], store?.dictionary(forKey: "assistPrograms") as? [String: String] ?? [:])
        assistKeeps = flag("assistKeeps", true)
        assistOpens = flag("assistOpens", false)
        // 0.4.0까지는 이름표와 이름의 짝만 적었다. 그것은 읽지 않고 새로 묻는다.
        assistKnown = store?.data(forKey: "assistKnown").flatMap { try? JSONDecoder().decode([String: [AssistModel]].self, from: $0) } ?? [:]
        let saved = store?.dictionary(forKey: "shortcuts") as? [String: [String]] ?? [:]
        shortcuts = Dictionary(uniqueKeysWithValues: saved.map { (CommandID($0), $1) })
        newDocumentFormat = store?.string(forKey: "newDocumentFormat") ?? "hwpx"
        zoom = store?.object(forKey: "zoom") as? Double ?? 1.25
        if let own = store?.array(forKey: "windowSize") as? [Double], own.count == 2 { windowSize = CGSize(width: own[0], height: own[1]) }
        // 처음 창에서 가로로 네다섯 쪽이다.
        gridZoom = store?.object(forKey: "gridZoom") as? Double ?? 0.34
        // 배율을 정해 쓰던 사람에게는 그 배율이 남는다.
        // 0.4까지는 폭 맞춤을 켰는지만 적었다.
        fit = store?.string(forKey: "fit").flatMap(PageView.Fit.init) ?? (store?.object(forKey: "fitsWidth") as? Bool ?? (store?.object(forKey: "zoom") == nil) ? .width : .none)
        if let own = store?.array(forKey: "livePanelOffset") as? [Double], own.count == 2 { livePanelOffset = CGPoint(x: own[0], y: own[1]) }
    }

    /// 새로 여는 창이 따르는 모습. 창에서 바꾸면 다음 창도 그렇게 열린다.
    var view: ViewOptions {
        didSet {
            guard view != oldValue else { return }
            save(["layout": view.layout.rawValue, "ribbonOpen": view.ribbonOpen, "sidebar": view.sidebar, "inspectors": view.inspectors.map(\.rawValue).sorted(), "ruler": view.ruler, "lineNumbers": view.lineNumbers, "spread": view.spread, "paged": view.paged])
        }
    }

    /// 창틀의 모습. 아직 고른 적이 없으면 비어 있다.
    var look: Look.Choice? {
        didSet {
            guard let look, look != oldValue else { return }
            save(["look": look.style.rawValue, "lookCover": Double(look.cover)])
            tell(Self.changed)
        }
    }

    /// 고른 것, 없으면 처음 모습
    var shownLook: Look.Choice { look ?? Look.usual }

    /// 켜져 있는 동안 Dock에 보일 아이콘
    var icon: Logo {
        didSet {
            guard icon != oldValue else { return }
            save(["icon": icon.rawValue])
            tell(Self.changed)
        }
    }
    /// 아이콘의 색. 없으면 macOS의 아이콘 스타일을 따른다.
    var iconTint: Logo.Tint? {
        didSet {
            guard iconTint != oldValue else { return }
            save(["iconTint": iconTint?.rawValue ?? ""])
            tell(Self.changed)
        }
    }
    /// 지금 보일 색. macOS는 앱 묶음의 아이콘만 스타일에 맞춰 바꾸므로, 우리가 그려 입히는 것은 스스로 맞춘다. 이 값은 공개된 것이 아니라서 읽지 못하면 붉은 것이다.
    var shownTint: Logo.Tint {
        if let iconTint { return iconTint }
        let style = Self.systemIcons() ?? ""
        let isDark = style.contains("Dark") || style.contains("Automatic") && UserDefaults.standard.string(forKey: "AppleInterfaceStyle") == "Dark"
        return isDark ? .black : .red
    }
    /// 시험은 이 Mac의 설정에 기대지 않고 이것을 바꾼다.
    static var systemIcons: () -> String? = { UserDefaults.standard.string(forKey: "AppleIconAppearanceTheme") }

    /// 틀린 낱말에 밑줄을 긋는가
    var spelling: Bool {
        didSet {
            guard spelling != oldValue else { return }
            save(["spelling": spelling])
            tell(Self.changed)
        }
    }

    /// 새 판이 나왔는지 하루에 한 번 확인하는가. 꺼도 사람이 시키면 확인한다.
    var updatesDaily: Bool {
        didSet {
            guard updatesDaily != oldValue else { return }
            save(["updatesDaily": updatesDaily])
            tell(Self.changed)
        }
    }

    /// 문서를 열면 맨 앞 윈도우의 새 탭이 되는가. 아니면 저마다 새 윈도우다.
    var opensTabs: Bool { didSet { if opensTabs != oldValue { save(["opensTabs": opensTabs]) } } }

    /// 첫 화면에서 한글 문서를 두컴으로 열자는 안내를 닫았거나 그렇게 바꿨다.
    var hasSeenOpener: Bool { didSet { if hasSeenOpener != oldValue { save(["openerSeen": hasSeenOpener]) } } }

    // MARK: 두컴 AI

    /// 켜기 전에는 단추도 프로세스도 없다.
    var assistIsOn: Bool {
        didSet {
            guard assistIsOn != oldValue else { return }
            save(["assist": assistIsOn])
            tell(Self.changed)
        }
    }

    /// 어느 AI에게 부탁할지 한 번 골랐다. 그때 글이 어디로 가는지 말했다.
    var assistIsReady: Bool { didSet { if assistIsReady != oldValue { save(["assistReady": assistIsReady]) } } }
    /// 보통 부탁할 AI
    var assistAgent: String? { didSet { if assistAgent != oldValue { save(["assistAgent": assistAgent ?? ""]); tell(Self.changed) } } }
    /// 새로 연 문서의 모드. '자동'은 고른 창에서만 이어진다.
    var assistMode: Assistant.Mode { didSet { if assistMode != oldValue { save(["assistMode": assistMode.rawValue]) } } }
    /// AI마다 고른 모델과 노력 수준, 직접 고른 실행 파일. 없으면 저절로 정한다.
    var assistModels: [String: String] { didSet { if assistModels != oldValue { save(["assistModels": assistModels]); tell(Self.changed) } } }
    var assistEfforts: [String: String] { didSet { if assistEfforts != oldValue { save(["assistEfforts": assistEfforts]); tell(Self.changed) } } }
    var assistPrograms: [String: String] { didSet { if assistPrograms != oldValue { save(["assistPrograms": assistPrograms]); tell(Self.changed) } } }

    /// 지난 대화를 이 Mac에 남기는가. 암호 문서의 것은 켜 두어도 남기지 않는다.
    var assistKeeps: Bool {
        didSet {
            guard assistKeeps != oldValue else { return }
            if !assistKeeps { timesUnkept += 1 }
            save(["assistKeeps": assistKeeps])
            tell(Self.changed)
        }
    }
    /// 이번에 켠 뒤로 보관을 끈 횟수. 묻는 도중에 껐다 켠 것을 안다.
    private(set) var timesUnkept = 0
    /// 터미널의 `doocom --open`이 열린 문서를 읽고 고치게 하는가. 켜기 전에는 문이 없다.
    var assistOpens: Bool { didSet { if assistOpens != oldValue { save(["assistOpens": assistOpens]); tell(Self.changed) } } }
    /// AI마다 마지막으로 받은 모델의 목록. 새로 묻지 못하는 동안 이것을 쓴다.
    var assistKnown: [String: [AssistModel]] {
        didSet {
            guard assistKnown != oldValue else { return }
            if let own = try? JSONEncoder().encode(assistKnown) { save(["assistKnown": own]) }
            tell(Self.changed)
        }
    }

    /// 기본값에서 바꾼 단축키. 빈 목록이면 끈 것이다.
    var shortcuts: [CommandID: [String]] {
        didSet {
            guard shortcuts != oldValue else { return }
            save(["shortcuts": Dictionary(uniqueKeysWithValues: shortcuts.map { ($0.name, $1) })])
            tell(Self.shortcutsChanged)
        }
    }

    var newDocumentFormat: String { didSet { save(["newDocumentFormat": newDocumentFormat]) } }
    /// 직접 정한 배율. 폭 맞춤이 정한 배율은 창마다 달라 적지 않는다.
    var zoom: Double {
        didSet {
            save(["zoom": zoom])
            fit = .none
        }
    }
    /// 새 창이 종이를 창에 어떻게 맞춰 여는가
    var fit: PageView.Fit { didSet { save(["fit": fit.rawValue]) } }

    /// 모든 쪽 보기의 배율. 본문의 것과 따로다.
    var gridZoom: Double { didSet { save(["gridZoom": gridZoom]) } }

    /// 마지막으로 쓰던 문서 창의 크기. 새 창이 따른다.
    var windowSize: CGSize? { didSet { windowSize.map { save(["windowSize": [$0.width, $0.height]]) } } }

    /// 모양 창을 사람이 옮겨 둔 자리. 문서 창의 왼쪽 위에서 창의 왼쪽 위까지다.
    var livePanelOffset: CGPoint? { didSet { livePanelOffset.map { save(["livePanelOffset": [$0.x, $0.y]]) } } }

    var keymap: Keymap { Keymap(overrides: shortcuts) }

    private func save(_ values: [String: Any]) { for (key, value) in values { store?.set(value, forKey: key) } }
    private func tell(_ name: Notification.Name) { NotificationCenter.default.post(name: name, object: self) }
}
