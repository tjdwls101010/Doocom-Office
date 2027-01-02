import Foundation

/// 앱 안의 스킬을 이 Mac의 AI 도구들이 읽는 자리에 잇고 끊는 일. 사본을 두지 않아 앱이 업데이트되면 스킬도 함께 바뀐다.
///
/// 우리 것은 '두컴 앱 안의 스킬을 가리키는 링크'뿐이다. 그 자리에 다른 것이 있으면 쓰지도 지우지도 않는다. 켜짐은 설정에 적지 않고 디스크에서 읽는다: 터미널에서 지웠으면 꺼진 것이다. 설정에는 우리가 만든 링크가 가리키던 곳만 적는다. 앱이 없어져 끊긴 링크는 누가 만든 것인지 디스크만 보고는 모른다.
struct SkillLinks {
    enum State: Equatable {
        case absent
        case ours
        /// 우리가 만들었는데 앱을 옮기거나 지워 끊겼다. 도구가 읽지 못하므로 꺼진 것이다.
        case broken
        /// 사람이 둔 폴더나, 다른 곳을 가리키는 링크
        case foreign
        /// Claude Code의 플러그인으로 이미 있다. 또 이으면 같은 스킬이 둘 보인다.
        case plugin
    }

    /// 도구가 읽는 자리 하나. 이 Mac에 있는 도구의 것만 있다.
    struct Place: Equatable {
        let link: URL
        let tools: [String]
        let state: State
        /// 켜고 끌 수 있는 자리인가
        var isOpen: Bool { [.absent, .ours, .broken].contains(state) }
    }

    /// 쓸 수 없던 폴더
    struct Trouble: Error { let folder: URL }

    let home: URL
    /// 이 앱 안의 스킬. 묶음 없이 돌면 없다.
    let skill: URL?
    /// 이 앱의 ID
    let identifier: String
    /// 만든 링크마다 가리키던 곳을 적는다.
    let store: UserDefaults?
    private static let key = "skillLinks"
    private var made: [String: String] { store?.dictionary(forKey: Self.key) as? [String: String] ?? [:] }
    private func note(_ link: URL, _ target: String?) {
        var own = made
        own[real(link)] = target
        store?.set(own, forKey: Self.key)
    }

    /// 상위 폴더가 링크여도 같은 자리면 같은 글이 되게 푼 경로. 마지막 것(링크 자신)은 풀지 않는다. 아직 없는 폴더는 있는 데까지만 푼다.
    private func real(_ link: URL) -> String {
        let folder = link.deletingLastPathComponent()
        let top = folder.deletingLastPathComponent().resolvingSymlinksInPath()
        return top.appending(path: folder.lastPathComponent).resolvingSymlinksInPath().appending(path: link.lastPathComponent).path
    }

    /// 도구가 있는지는 제 폴더로 안다. 셸을 띄워 찾지 않는다. Codex와 Antigravity는 `~/.agents/skills`를 함께 읽는다.
    private static let known: [(folder: String, tools: [(name: String, mark: String)])] = [
        (".claude/skills", [("Claude Code", ".claude")]),
        (".agents/skills", [("Codex", ".codex"), ("Antigravity", ".gemini")]),
    ]

    private static let name = "doocom"

    /// 이 Mac에 있는 도구의 자리와, 도구를 지운 뒤에도 남은 우리 링크의 자리
    var places: [Place] {
        var out: [Place] = []
        for (folder, tools) in Self.known {
            let link = home.appending(path: folder).appending(path: Self.name)
            let (own, state) = (tools.filter { Self.isFolder(home.appending(path: $0.mark)) }.map(\.name), state(of: link))
            guard !own.isEmpty || state == .ours || state == .broken else { continue }
            // 한쪽 폴더를 다른 쪽으로 이어 둔 사람에게는 두 자리가 하나다.
            if let at = out.firstIndex(where: { real($0.link) == real(link) }) {
                out[at] = Place(link: out[at].link, tools: out[at].tools + own, state: out[at].state)
            } else { out.append(Place(link: link, tools: own, state: state)) }
        }
        return out
    }

    /// 켜고 끌 수 있는 자리가 모두 이어졌는가. 일부만이면 `nil`이다.
    var isInstalled: Bool? {
        let own = places.filter(\.isOpen)
        if own.allSatisfy({ $0.state == .ours }) { return !own.isEmpty }
        return own.contains { $0.state == .ours } ? nil : false
    }

    /// 빈 자리와 끊긴 자리에 모두 잇는다. 하나가 안 되어도 나머지는 잇고, 안 된 것을 던진다.
    func install() throws {
        guard let skill else { return }
        try each(places.filter { $0.state == .absent || $0.state == .broken }) { own in
            if own.state == .broken { try remove(own.link) }
            // 도구를 지운 자리에 남은 것이다. 치우기만 한다.
            if own.tools.isEmpty { return }
            try FileManager.default.createDirectory(at: own.link.deletingLastPathComponent(), withIntermediateDirectories: true)
            // 그사이 무엇이 생겼으면 실패한다. 덮지 않는다.
            try FileManager.default.createSymbolicLink(at: own.link, withDestinationURL: skill)
            note(own.link, skill.path)
        }
    }

    /// 우리 링크만 지운다. 도구를 먼저 지웠어도 남기지 않는다.
    func remove() throws { try each(places.filter { $0.state == .ours || $0.state == .broken }) { try remove($0.link) } }

    /// 앱을 옮겨 끊긴 우리 링크를 지금 앱으로 다시 잇는다. 이어져 있는 것과 없던 것은 그대로 둔다.
    func repair() {
        guard let skill else { return }
        for own in places where own.state == .broken {
            guard (try? remove(own.link)) != nil, (try? FileManager.default.createSymbolicLink(at: own.link, withDestinationURL: skill)) != nil else { continue }
            note(own.link, skill.path)
        }
    }

    private func each(_ places: [Place], _ act: (Place) throws -> Void) throws {
        var failed: URL?
        for own in places { do { try act(own) } catch { failed = failed ?? own.link.deletingLastPathComponent() } }
        if let failed { throw Trouble(folder: failed) }
    }

    /// 링크 하나만 지운다. 그사이 다른 것이 되었으면 두고, 폴더가 되었으면 실패한다. `removeItem`은 폴더면 그 안까지 지운다.
    private func remove(_ link: URL) throws {
        guard [.ours, .broken].contains(state(of: link)) else { return }
        if Darwin.unlink(link.path) != 0 { throw POSIXError(.init(rawValue: errno) ?? .EIO) }
        // 그 뒤에 같은 곳을 가리키는 링크가 생기면 사람이 만든 것이다.
        note(link, nil)
    }

    private static func isFolder(_ url: URL) -> Bool {
        var isFolder: ObjCBool = false
        return FileManager.default.fileExists(atPath: url.path, isDirectory: &isFolder) && isFolder.boolValue
    }

    private func state(of link: URL) -> State {
        // `fileExists`는 링크를 따라가, 끊긴 링크를 없다고 한다.
        guard (try? FileManager.default.attributesOfItem(atPath: link.path)) != nil else { return link.path.contains("/.claude/") && hasPlugin ? .plugin : .absent }
        guard isOurs(link) else { return .foreign }
        return FileManager.default.isReadableFile(atPath: link.appending(path: "SKILL.md").path) ? .ours : .broken
    }

    private func isOurs(_ link: URL) -> Bool {
        guard let path = try? FileManager.default.destinationOfSymbolicLink(atPath: link.path) else { return false }
        // 가리키는 곳이 있으면 macOS가 따라간 끝의 앱이 누구인지 묻고, 없으면 우리가 적어 둔 것과 견준다. 링크에 적힌 글만으로 셈하면, 상위 폴더가 링크일 때 다른 앱을 우리 것으로 본다.
        let inside = "/Contents/Resources/Skills/\(Self.name)"
        guard FileManager.default.fileExists(atPath: link.path) else { return made[real(link)] == path }
        let target = link.resolvingSymlinksInPath().path
        guard target.hasSuffix(".app" + inside) else { return false }
        return NSDictionary(contentsOf: URL(filePath: String(target.dropLast(inside.count))).appending(path: "Contents/Info.plist"))?["CFBundleIdentifier"] as? String == identifier
    }

    /// `~/.claude/settings.json`은 읽기만 한다.
    private var hasPlugin: Bool {
        guard let data = try? Data(contentsOf: home.appending(path: ".claude/settings.json")), let all = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return false }
        // 이름을 바꾸기 전에 설치한 사람은 마켓플레이스를 새로 읽을 때까지 옛 이름이다.
        return ["doocom@doocom", "hancom@doocom"].contains { (all["enabledPlugins"] as? [String: Any])?[$0] as? Bool == true }
    }
}

extension SkillLinks {
    /// 이 앱과 이 사람의 홈 폴더
    static var own: SkillLinks {
        let skill = Bundle.main.resourceURL?.appending(path: "Skills/\(name)")
        return SkillLinks(home: FileManager.default.homeDirectoryForCurrentUser, skill: skill.flatMap { FileManager.default.fileExists(atPath: $0.appending(path: "SKILL.md").path) ? $0 : nil }, identifier: Bundle.main.bundleIdentifier ?? "", store: .standard)
    }
}
