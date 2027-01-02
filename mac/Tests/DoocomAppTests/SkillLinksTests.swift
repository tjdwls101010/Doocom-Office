import AppKit
import DesignSystem
import DoocomKit
import Testing
@testable import DoocomApp

/// 스킬을 이 Mac의 AI 도구가 읽는 자리에 잇고 끊는다. 진짜 홈 폴더 대신 임시 폴더에서 한다.
struct SkillLinksTests {
    private let files = FileManager.default
    private let root: URL
    private let home: URL
    private let links: SkillLinks
    private let store = UserDefaults(suiteName: "doocom-skills-\(UUID().uuidString)")!
    private var claude: URL { home.appending(path: ".claude/skills/doocom") }
    private var shared: URL { home.appending(path: ".agents/skills/doocom") }

    init() throws {
        root = try temporaryFolder()
        home = root.appending(path: "home")
        try files.createDirectory(at: home, withIntermediateDirectories: true)
        links = SkillLinks(home: home, skill: try Self.app(at: root.appending(path: "Applications/Doocom Office.app")), identifier: "test.doocom", store: store)
    }

    /// 스킬이 든 앱을 만들고, 그 안의 스킬의 자리를 준다.
    private static func app(at url: URL, identifier: String = "test.doocom") throws -> URL {
        let skill = url.appending(path: "Contents/Resources/Skills/doocom")
        try FileManager.default.createDirectory(at: skill, withIntermediateDirectories: true)
        try "스킬".write(to: skill.appending(path: "SKILL.md"), atomically: true, encoding: .utf8)
        try #require(NSDictionary(dictionary: ["CFBundleIdentifier": identifier])).write(to: url.appending(path: "Contents/Info.plist"))
        return skill
    }

    private func has(_ tools: String...) throws { for own in tools { try files.createDirectory(at: home.appending(path: own), withIntermediateDirectories: true) } }
    private func target(_ link: URL) -> String? { try? files.destinationOfSymbolicLink(atPath: link.path) }
    private func exists(_ url: URL) -> Bool { (try? files.attributesOfItem(atPath: url.path)) != nil }
    /// 홈 폴더에 있는 것 모두. 폴더는 이름만, 파일은 내용까지, 링크는 가리키는 곳까지다.
    private func everything() throws -> [String: String] {
        var out: [String: String] = [:]
        for case let path as String in try #require(files.enumerator(atPath: home.path)) {
            let url = home.appending(path: path)
            out[path] = target(url).map { "→ \($0)" } ?? (try? String(contentsOf: url, encoding: .utf8)) ?? "폴더"
        }
        return out
    }

    @Test("도구가 없으면 이을 곳이 없고, 켜도 폴더를 만들지 않는다")
    func noTools() throws {
        #expect(links.places.isEmpty && links.isInstalled == false)
        try links.install()
        #expect(try everything().isEmpty)
    }

    @Test("있는 도구의 자리에만 잇는다. Codex와 Antigravity는 한 자리를 함께 쓴다", arguments: [([".claude"], ["Claude Code"], true, false), ([".codex"], ["Codex"], false, true), ([".gemini"], ["Antigravity"], false, true), ([".claude", ".codex", ".gemini"], ["Claude Code", "Codex", "Antigravity"], true, true)])
    func installing(_ own: (folders: [String], tools: [String], inClaude: Bool, inShared: Bool)) throws {
        for folder in own.folders { try has(folder) }
        #expect(links.places.flatMap(\.tools) == own.tools && links.places.allSatisfy { $0.state == .absent } && links.isInstalled == false)
        try links.install()
        let skill = try #require(links.skill).path
        #expect((target(claude) == skill) == own.inClaude && (target(shared) == skill) == own.inShared)
        #expect(exists(home.appending(path: ".claude")) == own.folders.contains(".claude") && exists(home.appending(path: ".codex")) == own.folders.contains(".codex"))
        #expect(links.isInstalled == true && links.places.allSatisfy { $0.state == .ours })
        #expect(try String(contentsOf: (own.inClaude ? claude : shared).appending(path: "SKILL.md"), encoding: .utf8) == "스킬")
        // 또 켜도 그대로고, 끄면 링크만 없어진다. 앱 안의 스킬은 남는다.
        try links.install()
        try links.remove()
        #expect(!exists(claude) && !exists(shared) && links.isInstalled == false && files.fileExists(atPath: skill + "/SKILL.md"))
        try links.install()
        #expect(links.isInstalled == true)
    }

    @Test("그 자리에 있던 남의 것은 켜고 끄고 고쳐 이어도 그대로다. 나머지 자리는 된다")
    func foreign() throws {
        try has(".claude/skills", ".codex")
        let mine = root.appending(path: "mine")
        try files.createDirectory(at: mine, withIntermediateDirectories: true)
        try "내가 쓴 것".write(to: mine.appending(path: "SKILL.md"), atomically: true, encoding: .utf8)
        let other = try Self.app(at: root.appending(path: "Other.app"), identifier: "someone.else")
        // 사람이 만든 폴더, 파일, 다른 곳을 가리키는 링크, 이름이 비슷한 다른 앱의 것, 다른 곳을 가리키다 끊긴 링크
        let makes: [(String, (URL) throws -> Void)] = [
            ("폴더", { try self.files.copyItem(at: mine, to: $0) }), ("파일", { try "파일".write(to: $0, atomically: true, encoding: .utf8) }),
            ("링크", { try self.files.createSymbolicLink(at: $0, withDestinationURL: mine) }), ("다른 앱", { try self.files.createSymbolicLink(at: $0, withDestinationURL: other) }),
            ("끊긴 링크", { try self.files.createSymbolicLink(atPath: $0.path, withDestinationPath: "/없는 곳/doocom") }),
            ("이름이 같은 앱을 사람이 이어 둔 끊긴 링크", { try self.files.createSymbolicLink(atPath: $0.path, withDestinationPath: "/Volumes/외장/Doocom Office.app/Contents/Resources/Skills/doocom") }),
            ("이름이 다른 앱의 끊긴 링크", { try self.files.createSymbolicLink(atPath: $0.path, withDestinationPath: "/없는 곳/Other.app/Contents/Resources/Skills/doocom") }),
        ]
        for (name, make) in makes {
            try make(claude)
            let before = try everything()
            #expect(links.places.map(\.state) == [.foreign, .absent] && links.isInstalled == false, "\(name)")
            links.repair()
            #expect(try everything() == before, "\(name)")
            try links.install()
            #expect(links.places.map(\.state) == [.foreign, .ours] && links.isInstalled == true, "\(name)")
            try links.remove()
            #expect(try everything().filter { !$0.key.hasPrefix(".agents") } == before, "\(name)")
            #expect(try !exists(shared) && String(contentsOf: mine.appending(path: "SKILL.md"), encoding: .utf8) == "내가 쓴 것")
            try files.removeItem(at: claude)
            try? files.removeItem(at: home.appending(path: ".agents"))
        }
    }

    @Test("일부만 이어져 있으면 섞인 값이고, 켜면 모두, 끄면 이은 것만 없어진다")
    func partly() throws {
        try has(".claude")
        try links.install()
        try has(".gemini")
        #expect(links.isInstalled == nil)
        try links.install()
        #expect(links.isInstalled == true)
        try files.removeItem(at: claude)
        #expect(links.isInstalled == nil)
        try links.remove()
        #expect(links.isInstalled == false && !exists(shared))
    }

    @Test("앱을 옮겨 끊긴 우리 링크만 지금 자리로 다시 잇는다. 아직 이어진 것은 두고, 없던 것을 만들지 않는다")
    func moving() throws {
        try has(".claude", ".codex")
        let old = SkillLinks(home: home, skill: try Self.app(at: root.appending(path: "Downloads/Doocom Office.app")), identifier: "test.doocom", store: store)
        try old.install()
        try files.removeItem(at: shared)
        links.repair()
        #expect(target(claude) == old.skill?.path, "두 곳에 있으면 이어진 쪽을 쓴다")
        try files.removeItem(at: root.appending(path: "Downloads"))
        #expect(links.places.map(\.state) == [.broken, .absent] && links.isInstalled == false, "끊긴 것은 도구가 읽지 못한다")
        links.repair()
        #expect(target(claude) == links.skill?.path && !exists(shared))
        // 앱의 이름을 바꿔 끊긴 것도 우리가 만든 것이면 안다. 켜는 것도 다시 잇는다.
        let first = root.appending(path: "Applications/Doocom Office.app")
        try files.moveItem(at: first, to: root.appending(path: "Applications/두컴.app"))
        let renamed = SkillLinks(home: home, skill: root.appending(path: "Applications/두컴.app/Contents/Resources/Skills/doocom"), identifier: "test.doocom", store: store)
        #expect(renamed.places.first?.state == .broken)
        try renamed.install()
        #expect(renamed.isInstalled == true && target(claude) == renamed.skill?.path)
        try files.moveItem(at: root.appending(path: "Applications/두컴.app"), to: first)
        try renamed.remove()
        #expect(!exists(claude) && !exists(shared))
        // 스킬이 없는 채로 켠 앱(개발하며 묶음 없이 돌린 것)은 건드리지 않는다.
        try files.createSymbolicLink(atPath: claude.path, withDestinationPath: root.path + "/없는 곳/Doocom Office.app/Contents/Resources/Skills/doocom")
        SkillLinks(home: home, skill: nil, identifier: "test.doocom", store: store).repair()
        #expect(target(claude)?.contains("없는 곳") == true)
    }

    @Test("도구를 먼저 지웠어도 끄면 우리 링크가 남지 않는다. 앱 안의 스킬이 비었으면 켜진 것이 아니다")
    func leftovers() throws {
        try has(".claude", ".codex")
        try links.install()
        for own in [".claude", ".codex"] { #expect(files.fileExists(atPath: home.appending(path: own).path)) }
        try files.removeItem(at: home.appending(path: ".codex"))
        #expect(links.places.map(\.tools) == [["Claude Code"], []] && links.isInstalled == true)
        try links.remove()
        #expect(!exists(claude) && !exists(shared) && links.places.count == 1)
        try links.install()
        try files.removeItem(at: try #require(links.skill).appending(path: "SKILL.md"))
        #expect(links.places.first?.state == .broken && links.isInstalled == false)
    }

    @Test("두 자리를 한 폴더로 이어 두었으면 한 번만 잇고 실패했다고 하지 않는다. 플러그인이 있으면 그 폴더에는 잇지 않는다")
    func sameFolder() throws {
        try has(".claude/skills", ".codex", ".agents")
        try files.createSymbolicLink(at: shared.deletingLastPathComponent(), withDestinationURL: claude.deletingLastPathComponent())
        #expect(links.places.map(\.tools) == [["Claude Code", "Codex"]])
        try links.install()
        #expect(links.isInstalled == true && target(claude) == links.skill?.path)
        try links.remove()
        #expect(!exists(claude) && !exists(shared))
        try #"{"enabledPlugins": {"doocom@doocom": true}}"#.write(to: home.appending(path: ".claude/settings.json"), atomically: true, encoding: .utf8)
        try links.install()
        #expect(links.places.map(\.state) == [.plugin] && !exists(claude))
        // `skills`가 아직 없고 그 위의 폴더가 이어져 있어도 한 자리다.
        for own in [".agents", ".claude"] { try files.removeItem(at: home.appending(path: own)) }
        try has(".claude")
        try files.createSymbolicLink(at: home.appending(path: ".agents"), withDestinationURL: home.appending(path: ".claude"))
        #expect(links.places.count == 1)
        try links.install()
        #expect(links.isInstalled == true)
    }

    @Test("상위 폴더가 링크면 상대 링크는 진짜 자리에서 따라간다. 거기 다른 앱이 있으면 남의 것이다")
    func relative() throws {
        try has(".claude", ".codex")
        let far = root.appending(path: "a/b/skills")
        try files.createDirectory(at: far, withIntermediateDirectories: true)
        try files.createSymbolicLink(at: claude.deletingLastPathComponent(), withDestinationURL: far)
        // 글자대로 따라가면 두컴의 앱이고, 진짜로는 다른 앱이다.
        _ = try Self.app(at: root.appending(path: "a/Some.app"), identifier: "someone.else")
        _ = try Self.app(at: home.appending(path: "Some.app"))
        try files.createSymbolicLink(atPath: far.appending(path: "doocom").path, withDestinationPath: "../../Some.app/Contents/Resources/Skills/doocom")
        #expect(links.places.first?.state == .foreign)
        try links.install()
        try links.remove()
        #expect(target(far.appending(path: "doocom"))?.hasPrefix("../../Some.app") == true)
    }

    @Test("끈 뒤에 사람이 같은 곳을 가리키는 링크를 두면 그것은 사람의 것이다")
    func forgetting() throws {
        try has(".claude/skills")
        let old = SkillLinks(home: home, skill: try Self.app(at: root.appending(path: "Old/Doocom Office.app")), identifier: "test.doocom", store: store)
        try old.install()
        try old.remove()
        try files.createSymbolicLink(atPath: claude.path, withDestinationPath: try #require(old.skill).path)
        try files.removeItem(at: root.appending(path: "Old"))
        links.repair()
        #expect(links.places.map(\.state) == [.foreign] && target(claude) == old.skill?.path)
    }

    @Test("쓸 수 없는 폴더면 그 폴더를 말하고, 다른 자리는 잇는다")
    func unwritable() throws {
        try has(".claude/skills", ".codex")
        try files.setAttributes([.posixPermissions: 0o500], ofItemAtPath: claude.deletingLastPathComponent().path)
        defer { try? files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: claude.deletingLastPathComponent().path) }
        let error = #expect(throws: SkillLinks.Trouble.self) { try links.install() }
        #expect(error?.folder == claude.deletingLastPathComponent())
        #expect(links.places.map(\.state) == [.absent, .ours] && links.isInstalled == nil)
    }

    @Test("Claude Code의 플러그인으로 이미 있으면 그 자리는 잇지 않고, 설정 파일은 읽기만 한다")
    func plugin() throws {
        try has(".claude", ".codex")
        let settings = home.appending(path: ".claude/settings.json")
        for (text, isPlugin) in [(#"{"enabledPlugins": {"doocom@doocom": true}}"#, true), (#"{"enabledPlugins": {"hancom@doocom": true}}"#, true), (#"{"enabledPlugins": {"doocom@doocom": false}}"#, false), (#"{"enabledPlugins": {"other@doocom": true}}"#, false), ("깨진 파일", false)] {
            try text.write(to: settings, atomically: true, encoding: .utf8)
            #expect(links.places.map(\.state) == [isPlugin ? .plugin : .absent, .absent], "\(text)")
            try links.install()
            #expect(exists(claude) != isPlugin && exists(shared) && links.isInstalled == true)
            #expect(try String(contentsOf: settings, encoding: .utf8) == text)
            try links.remove()
        }
        // 이은 뒤에 플러그인을 켰으면 끌 수 있어야 한다.
        try links.install()
        try #"{"enabledPlugins": {"doocom@doocom": true}}"#.write(to: settings, atomically: true, encoding: .utf8)
        #expect(links.places.first?.state == .ours)
        try links.remove()
        #expect(!exists(claude))
    }
}

/// 설정의 상자
@MainActor
struct SkillSettingTests {
    private let files = FileManager.default
    private let home: URL
    private let links: SkillLinks

    init() throws {
        let root = try temporaryFolder()
        home = root.appending(path: "home")
        let skill = root.appending(path: "Doocom Office.app/Contents/Resources/Skills/doocom")
        for own in [home, skill] { try files.createDirectory(at: own, withIntermediateDirectories: true) }
        try NSDictionary(dictionary: ["CFBundleIdentifier": "test.doocom"]).write(to: root.appending(path: "Doocom Office.app/Contents/Info.plist"))
        try "스킬".write(to: skill.appending(path: "SKILL.md"), atomically: true, encoding: .utf8)
        links = SkillLinks(home: home, skill: skill, identifier: "test.doocom", store: nil)
    }

    private func has(_ folders: String...) throws { for own in folders { try files.createDirectory(at: home.appending(path: own), withIntermediateDirectories: true) } }
    private func words(_ view: NSView) -> [String] { view.descendants(NSTextField.self).filter { !$0.isHiddenOrHasHiddenAncestor }.map(\.stringValue) }
    private func pane(_ preferences: Preferences, isSettled: Bool = true) -> (AssistPane, SkillSetting, CheckBox) {
        let setting = SkillSetting(links, isSettled: { isSettled })
        return (AssistPane(preferences: preferences, skill: setting), setting, setting.descendant(CheckBox.self)!)
    }
    private func shoot(_ pane: AssistPane, _ name: String) throws {
        let back = Surface(Palette.sheet)
        back.frame = CGRect(x: 0, y: 0, width: 560, height: 400)
        pane.pin(to: back)
        try Screen.shoot(back, name)
        #expect(Screen.faults(in: back).isEmpty, "\(name): \(Screen.faults(in: back))")
    }

    @Test("두컴 AI를 꺼 두어도 스킬은 설치할 수 있고, 켜면 도구마다 링크가 생긴다. 체크는 디스크를 따른다")
    func turning() throws {
        try has(".claude", ".codex")
        let preferences = Preferences(store: nil)
        let (pane, setting, box) = pane(preferences)
        #expect(!preferences.assistIsOn && !box.isHiddenOrHasHiddenAncestor && box.isEnabled && box.state == .off)
        #expect(pane.descendants(CheckBox.self).filter { !$0.isHiddenOrHasHiddenAncestor }.map(\.title) == ["두컴 AI 사용", "터미널의 AI에 doocom 스킬 설치"])
        #expect(words(setting).contains("“한글로 보고서 써 줘”라고 요청하면 Claude Code와 Codex가 두컴으로 문서를 만듭니다."))
        try shoot(pane, "skill-off")
        box.press()
        #expect(links.isInstalled == true && box.state == .on)
        // 터미널에서 지우고 돌아왔다.
        try files.removeItem(at: home.appending(path: ".claude/skills/doocom"))
        try files.removeItem(at: home.appending(path: ".agents/skills/doocom"))
        NotificationCenter.default.post(name: NSApplication.didBecomeActiveNotification, object: nil)
        #expect(box.state == .off)
        preferences.assistIsOn = true
        #expect(pane.descendants(CheckBox.self).last { !$0.isHiddenOrHasHiddenAncestor }?.title == "터미널에서 열린 문서 사용")
    }

    @Test("남의 스킬이 있는 자리는 말하고 보여 주며, 나머지는 켠다. 켤 것이 없으면 상자가 꺼져 있고 까닭이 있다")
    func reasons() throws {
        let preferences = Preferences(store: nil)
        func look(_ isSettled: Bool = true) -> (AssistPane, [String], CheckBox) { let own = pane(preferences, isSettled: isSettled); return (own.0, words(own.1), own.2) }
        var (_, told, box) = look()
        #expect(!box.isEnabled && told == ["이 Mac에 Claude Code, Codex, Antigravity 중 하나가 있으면 설치할 수 있습니다."])
        try has(".claude/skills/doocom", ".codex", ".gemini")
        let view: AssistPane
        (view, told, box) = look()
        #expect(box.isEnabled && told.contains("“한글로 보고서 써 줘”라고 요청하면 Codex와 Antigravity가 두컴으로 문서를 만듭니다.") && told.contains("Claude Code: 다른 doocom 스킬이 이미 있습니다."))
        #expect(view.descendants(ToolButton.self).contains { $0.title == "Finder에서 보기" || $0.accessibilityLabel() == "Finder에서 보기" })
        box.press()
        #expect(box.state == .on && files.fileExists(atPath: home.appending(path: ".claude/skills/doocom").path))
        try shoot(view, "skill-foreign")
        try links.remove()
        (_, told, box) = look(false)
        #expect(!box.isEnabled && box.state == .off && told == ["앱을 응용 프로그램 폴더로 이동한 후 설치하세요."])
        for own in [".codex", ".gemini"] { try files.removeItem(at: home.appending(path: own)) }
        (_, told, box) = look()
        #expect(!box.isEnabled && told == ["Claude Code: 다른 doocom 스킬이 이미 있습니다."])
    }

    @Test("하나만 이어졌고 나머지에 쓸 수 없으면, 다시 눌러 이어진 것을 끌 수 있다. 옮길 자리에서 켠 앱은 이미 설치된 것을 켜진 대로 보이고 끌 수만 있다")
    func turningOff() throws {
        try has(".claude/skills", ".codex")
        let folder = home.appending(path: ".claude/skills").path
        try files.setAttributes([.posixPermissions: 0o500], ofItemAtPath: folder)
        defer { try? files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder) }
        let (_, setting, box) = pane(Preferences(store: nil))
        box.press()
        #expect(links.isInstalled == nil && box.state == .on && words(setting).contains { $0.contains("쓸 수 없어") })
        box.press()
        #expect(links.isInstalled == false && box.state == .off)
        try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder)
        box.press()
        let (_, _, other) = pane(Preferences(store: nil), isSettled: false)
        #expect(other.state == .on && other.isEnabled)
        other.press()
        #expect(links.isInstalled == false && !other.isEnabled)
    }

    @Test("쓸 수 없는 폴더면 어느 폴더인지 말하고, 그 말은 다시 누를 때까지 남는다")
    func refused() throws {
        try has(".claude/skills")
        let folder = home.appending(path: ".claude/skills").path
        try files.setAttributes([.posixPermissions: 0o500], ofItemAtPath: folder)
        defer { try? files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder) }
        let (view, setting, box) = pane(Preferences(store: nil))
        box.press()
        #expect(box.state == .off && words(setting).contains { $0.contains(".claude/skills 폴더에 쓸 수 없어 스킬을 설치할 수 없습니다") })
        NotificationCenter.default.post(name: NSApplication.didBecomeActiveNotification, object: nil)
        #expect(words(setting).contains { $0.contains("쓸 수 없어") })
        try shoot(view, "skill-refused")
        try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder)
        box.press()
        #expect(box.state == .on && !words(setting).contains { $0.contains("쓸 수 없어") })
    }
}
