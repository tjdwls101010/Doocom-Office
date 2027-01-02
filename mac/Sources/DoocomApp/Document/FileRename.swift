import Foundation

/// 파일 하나의 이름을 안전하게 바꾸는 일. 확장자는 지키고, 있는 파일을 덮지 않고, 고치기 시작한 뒤에 그 자리에 온 남의 파일은 건드리지 않는다.
@MainActor
struct FileRename {
    enum Outcome: Equatable {
        /// 바꿀 것이 없다.
        case same
        case done(URL)
        /// 바꾸지 않은 까닭
        case refused(String)
    }

    /// 고치기 시작할 때의 그 파일. 그사이 밖에서 옮겨 가고 같은 자리에 남의 파일이 왔을 수 있다.
    private let origin: URL
    private let identity: (any NSObjectProtocol)?
    /// 사람에게 보이는 이름과, 점까지 든 확장자
    let (name, suffix): (String, String)

    init(_ file: URL) {
        (origin, identity) = (file, Self.identity(file))
        (name, suffix) = (Self.shown(file.deletingPathExtension().lastPathComponent), file.pathExtension.isEmpty ? "" : ".\(file.pathExtension)")
    }

    private static func identity(_ url: URL) -> (any NSObjectProtocol)? {
        // URL은 한 번 물은 값을 기억한다. 늘 지금 것을 본다.
        (try? URL(filePath: url.path).resourceValues(forKeys: [.fileResourceIdentifierKey]))?.fileResourceIdentifier
    }

    /// 사람에게 보이는 이름. Finder는 이름의 빗금을 디스크에 쌍점으로 적는다.
    static func shown(_ name: String) -> String { name.replacing(":", with: "/") }

    /// 확장자를 뺀 새 이름으로 바꾼다. `now`는 그 파일이 지금 있는 곳이고, 그 파일을 지켜보는 것이 `presenter`면 저에게는 알리지 않는다. 옮긴 자리는 다른 것들에게 알리기 전에 `moved`로 준다.
    func rename(to typed: String, now: URL?, presenter: (any NSFilePresenter)? = nil, moved: @escaping (URL) -> Void = { _ in }) -> Outcome {
        let typed = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let now, !typed.isEmpty, typed != name else { return .same }
        let new = now.deletingLastPathComponent().appending(path: typed.replacing("/", with: ":") + suffix)
        // 대소문자만 바꾸면 같은 파일이 있다고 나온다.
        let isSame = identity.map { $0.isEqual(Self.identity(new)) } ?? false
        if typed.hasPrefix(".") { return .refused("파일 이름은 점으로 시작할 수 없습니다") }
        if now != origin || identity.map({ !$0.isEqual(Self.identity(now)) }) ?? true { return .refused("파일이 이동했거나 변경되어 이름을 변경하지 않았습니다") }
        if FileManager.default.fileExists(atPath: new.path), !isSame { return .refused(Self.taken(new)) }
        return Self.move(from: now, to: new, isSame: isSame, presenter, moved).map(Outcome.refused) ?? .done(new)
    }

    private static func taken(_ url: URL) -> String { "“\(shown(url.lastPathComponent))”이 이미 있습니다. 다른 이름을 입력하세요" }

    /// 옮기고, 못 했으면 까닭을 준다. `NSDocument.move`는 그사이 그 자리에 온 파일을 갈아 치운다. 있으면 실패하는 이름 바꾸기를 쓴다.
    private static func move(from old: URL, to new: URL, isSame: Bool, _ presenter: (any NSFilePresenter)?, _ moved: (URL) -> Void) -> String? {
        var (trouble, failure): (String?, NSError?) = (nil, nil)
        let coordinator = NSFileCoordinator(filePresenter: presenter)
        coordinator.coordinate(writingItemAt: old, options: .forMoving, writingItemAt: new, options: [], error: &failure) { from, to in
            coordinator.item(at: from, willMoveTo: to)
            var code = renamex_np(from.path, to.path, isSame ? 0 : UInt32(RENAME_EXCL)) == 0 ? 0 : errno
            // 이 방법을 모르는 파일 시스템(서버, exFAT)에서는 Foundation의 것도 있는 파일을 덮지 않는다.
            if code == ENOTSUP || code == EINVAL { do { try FileManager.default.moveItem(at: from, to: to); code = 0 } catch { return trouble = "이름을 변경할 수 없습니다: \(error.localizedDescription)" } }
            guard code == 0 else { return trouble = code == EEXIST ? taken(to) : "이름을 변경할 수 없습니다: \(String(cString: strerror(code)))" }
            coordinator.item(at: from, didMoveTo: to)
            moved(to)
        }
        return trouble ?? failure.map { "이름을 변경할 수 없습니다: \($0.localizedDescription)" }
    }
}
