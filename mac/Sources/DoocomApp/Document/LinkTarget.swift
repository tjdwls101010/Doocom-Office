import AppKit
import DoocomKit
import UniformTypeIdentifiers

/// 하이퍼링크가 가리키는 곳. 문서에 적힌 주소는 누가 적었는지 알 수 없으므로, 웹과 전자우편만 묻지 않고 연다.
enum LinkTarget: Equatable {
    /// 바로 연다. `http`, `https`, `mailto`뿐이다.
    case open(URL)
    /// 무엇을 여는지 보이고 묻는다.
    case ask(URL)
    case bookmark(String)
    /// 열 수 없는 까닭
    case refuse(String)

    /// 대화상자에 친 주소를 문서에 적을 꼴로. 웹 주소에 `https://`를 빠뜨리면 링크가 열리지 않으므로 붙여 준다.
    static func completed(_ typed: String, kind: String) -> String {
        let text = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        let isMail = text.lowercased().hasPrefix("mailto:")
        switch kind {
        case "web": return text.isEmpty || isMail || text.contains("://") ? text : "https://" + text
        case "mail": return isMail ? String(text.dropFirst(7)) : text
        default: return text
        }
    }

    /// `folder`는 문서가 든 폴더다. 상대 경로는 거기서 찾는다.
    init(_ field: FieldEntry, folder: URL?) {
        let target = (field.target ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        switch field.link {
        case "bookmark": self = .bookmark(target)
        case "mail": self = URL(string: "mailto:" + target).map(LinkTarget.open) ?? .refuse("전자우편 주소를 읽을 수 없습니다: \(target)")
        case "web" where !target.contains("://") && !target.contains("\\"):
            // `www.example.com`처럼 적은 것도 있고 `mailto:`나 다른 앱의 주소일 수도 있다.
            // `www.example.com:8080`은 점이 든 앞부분이 갈래로 읽힌다.
            let scheme = URL(string: target)?.scheme.flatMap { $0.contains(".") ? nil : $0.lowercased() }
            let url = scheme == nil ? URL(string: "https://" + target) : URL(string: target)
            self = url.map { scheme == "mailto" ? .open($0) : $0.isFileURL ? Self.file($0) : .ask($0) } ?? .refuse("주소를 읽을 수 없습니다: \(target)")
        default:
            guard target.contains("://"), let url = URL(string: target), let scheme = url.scheme?.lowercased() else {
                self = Self.file(target, folder)
                return
            }
            self = url.isFileURL ? Self.file(url) : ["http", "https"].contains(scheme) && url.host()?.isEmpty == false ? .open(url) : .ask(url)
        }
    }

    private static func file(_ path: String, _ folder: URL?) -> LinkTarget {
        guard !path.isEmpty else { return .refuse("링크에 주소가 없습니다") }
        if path.hasPrefix("/") { return file(URL(filePath: path)) }
        guard let folder else { return .refuse("문서를 저장한 뒤에 열 수 있습니다: \(path)") }
        return file(folder.appending(path: path.replacing("\\", with: "/")))
    }

    /// 다른 것을 실행하거나 다른 주소로 이어지는 파일들
    private static let unsafe = [UTType.application, .executable, .script, .internetLocation, .symbolicLink, .aliasFile, UTType("com.apple.terminal.settings")].compactMap { $0 }

    /// 앱이나 스크립트는 물어도 열지 않는다. 이름만 보고는 무엇을 하는지 알 수 없다.
    private static func file(_ url: URL) -> LinkTarget {
        let url = url.standardizedFileURL.resolvingSymlinksInPath()
        let known = try? url.resourceValues(forKeys: [.contentTypeKey, .isExecutableKey, .isDirectoryKey])
        guard let known else { return .refuse("파일을 찾을 수 없습니다: \(url.path)") }
        let runs = known.contentType.map { type in unsafe.contains { type.conforms(to: $0) } } ?? true
        return runs || (known.isDirectory != true && known.isExecutable == true) ? .refuse("실행되는 파일이라 열지 않습니다: \(url.path)") : .ask(url)
    }

    /// 보이지 않는 글자로 다른 주소처럼 꾸밀 수 없게 드러낸 주소
    static func shown(_ url: URL) -> String {
        let text = url.isFileURL ? url.path : url.absoluteString
        return text.unicodeScalars.map { [.format, .control, .lineSeparator, .paragraphSeparator].contains($0.properties.generalCategory) ? "\\u{\(String($0.value, radix: 16))}" : String($0) }.joined()
    }

    /// 시험은 창을 띄우거나 다른 앱을 여는 대신 이 둘을 바꾼다.
    @MainActor static var confirm: (_ what: String) -> Bool = { what in
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = ("문서에 적힌 링크를 열까요?", what)
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "열기")
        return alert.runModal() == .alertSecondButtonReturn
    }
    @MainActor static var launch: (URL) -> Void = { NSWorkspace.shared.open($0) }
}

extension DocumentWindowController {
    func openLink(_ field: FieldEntry) {
        switch LinkTarget(field, folder: (document as? NSDocument)?.fileURL?.deletingLastPathComponent()) {
        case .open(let url): LinkTarget.launch(url)
        case .ask(let url): if LinkTarget.confirm(LinkTarget.shown(url)) { LinkTarget.launch(url) }
        case .bookmark(let name): go(toBookmark: name)
        case .refuse(let reason): say(reason, isUrgent: true)
        }
    }

    func go(toBookmark name: String) {
        guard let own = session.fields.first(where: { $0.isBookmark && $0.name == name }) else { return say("“\(name)”이라는 책갈피가 이 문서에 없습니다", isUrgent: true) }
        go(to: own.at, own.at)
    }

    func pageView(_ view: PageView, opensLinkOnPage page: Int, at point: CGPoint) -> Bool {
        let isObject = session.selectObject(onPage: page, at: point)
        if !isObject { session.move(toPage: page, point: point, extending: false) }
        guard let field = session.field, field.kind == "hyperlink" else { return false }
        // 줄의 빈 끝을 눌러도 커서는 가까운 링크에 붙는다. 글 위를 눌렀을 때만 연다.
        guard isObject || session.areas(from: field.at, to: field.end).contains(where: { $0.page == page && $0.rect.contains(point) }) else { return false }
        view.refresh(scrollToCaret: false)
        refreshNow()
        openLink(field)
        return true
    }
}

extension FieldEntry {
    var isBookmark: Bool { kind == "bookmark" }

    /// 글의 끝. 링크는 문단을 넘지 않고, 시작을 나타내는 글자 하나 뒤에 글이 온다.
    fileprivate var end: String {
        let parts = at.split(separator: "@")
        return "\(parts[0])@\((parts.last.flatMap { Int($0) } ?? 0) + 1 + text.utf16.count)"
    }
}
