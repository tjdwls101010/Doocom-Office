import DoocomKit
import Foundation

/// 복구본에 딸린 것. 무엇을 되살릴지 묻고, 되살린 문서를 원래 자리에 잇는 데 쓴다.
struct RecoveryInfo: Codable, Equatable, Sendable {
    let name: String
    /// 한 번도 저장하지 않은 문서면 `nil`이다.
    let original: URL?
    let written: Date
    /// 원본이 떼어 낼 때와 같은지 알아보는 값
    var revision = ""
    /// 복구본에 담지 못한 것
    var lost: [String] = []
}

/// 앱이 갑자기 끝나 남은 복구본
struct RecoveryCopy: Sendable {
    let slot: RecoverySlot
    let info: RecoveryInfo
    let document: URL
}

/// 복구본을 두는 폴더. 쓰고 지우는 일은 모두 한 줄로 세워 뒤에서 한다.
final class RecoveryStore: Sendable {
    let folder: URL
    let queue = DispatchQueue(label: "recovery", qos: .utility)
    private let trash: @Sendable (URL) throws -> Void

    /// 시험은 사용자의 휴지통 대신 다른 곳으로 보낸다.
    init(folder: URL, trash: @escaping @Sendable (URL) throws -> Void = { try FileManager.default.trashItem(at: $0, resultingItemURL: nil) }) { (self.folder, self.trash) = (folder, trash) }

    /// 새 문서 하나의 자리. 처음 쓸 때 폴더가 생긴다.
    func slot() -> RecoverySlot { RecoverySlot(folder: folder.appending(path: UUID().uuidString), queue: queue, trash: trash) }

    /// 주인이 없는 복구본들. 새것부터 준다.
    func leftovers() -> [RecoveryCopy] {
        queue.sync {
            let folders = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
            return folders.compactMap { RecoverySlot(folder: $0, queue: queue, trash: trash).claim() }.sorted { $0.info.written > $1.info.written }
        }
    }

    /// 맡긴 일이 끝날 때까지 기다린다.
    func finish() { queue.sync {} }
}

/// 문서 하나의 복구본이 사는 폴더
///
/// 복구본은 `new`에 다 쓴 뒤 번호를 이름으로 바꾸고, 그다음에 앞 번호를 지운다. 그래서 언제 죽어도 온전한 것이 하나는 남는다. 살아 있는 앱은 `lock`을 쥐고 있고, 앱이 어떻게 끝나든 운영체제가 풀어 준다.
final class RecoverySlot: @unchecked Sendable {
    let folder: URL
    /// 아래의 상태는 모두 이 줄에서만 만진다.
    private let queue: DispatchQueue
    private var lock: FileHandle?
    private let trash: @Sendable (URL) throws -> Void

    fileprivate init(folder: URL, queue: DispatchQueue, trash: @escaping @Sendable (URL) throws -> Void) { (self.folder, self.queue, self.trash) = (folder, queue, trash) }

    private static let documentName = "document"
    private static let infoName = "info.json"

    /// 복구본을 새로 쓴다. 끝나면 `done`에 실패한 까닭(없으면 `nil`)을 준다.
    func write(_ snapshot: DocumentSnapshot, _ info: RecoveryInfo, done: @escaping @Sendable (String?) -> Void) {
        queue.async {
            do {
                try self.replace(with: snapshot, info)
                done(nil)
            } catch { done(error.localizedDescription) }
        }
    }

    func remove() {
        queue.async {
            Self.alone(in: self.folder.deletingLastPathComponent()) { try? FileManager.default.removeItem(at: self.folder) }
            self.lock = nil
        }
    }

    /// 복구본을 휴지통으로 보내고 자리를 치운다. 꺼내면 바로 열 수 있게 문서만 사람이 아는 이름으로 보낸다. 보내지 못하면 복구본은 그대로 남는다.
    func discard(_ copy: RecoveryCopy) throws {
        try queue.sync {
            let files = FileManager.default
            let holder = folder.appending(path: "discarded")
            try? files.removeItem(at: holder)
            defer { try? files.removeItem(at: holder) }
            try files.createDirectory(at: holder, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
            let named = holder.appending(path: Self.name(of: copy))
            try files.copyItem(at: copy.document, to: named)
            try trash(named)
        }
        remove()
    }

    /// `보고서 (복구본).hwpx`. 저장한 적 없는 문서의 이름에는 확장자가 없고, 형식과 다른 확장자로 연 문서도 있어, 확장자는 내용을 보고 정한다. hwpx는 ZIP이라 `PK`로 시작한다.
    private static func name(of copy: RecoveryCopy) -> String {
        let start = (try? FileHandle(forReadingFrom: copy.document)).flatMap { try? $0.read(upToCount: 2) }
        let own = copy.info.name as NSString
        let name = ["hwp", "hwpx"].contains(own.pathExtension.lowercased()) ? own.deletingPathExtension : own as String
        let tail = " (복구본).\(start == Data("PK".utf8) ? "hwpx" : "hwp")"
        // 이름의 한도는 255인데, Foundation은 한글을 풀어 적은 길이로 센다(한 글자가 둘이나 셋). 여유를 두고 자른다.
        var head = name.replacingOccurrences(of: "/", with: ":")
        while (head + tail).decomposedStringWithCanonicalMapping.utf16.count > 240 { head.removeLast() }
        return head + tail
    }

    private func replace(with snapshot: DocumentSnapshot, _ info: RecoveryInfo) throws {
        let files = FileManager.default
        // 사용자의 글이므로 다른 계정이 보지 못하게 한다.
        let store = folder.deletingLastPathComponent()
        try files.createDirectory(at: store, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try Self.alone(in: store) {
            try files.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            guard hold() else { throw CocoaError(.fileLocking) }
        }
        let fresh = folder.appending(path: "new")
        try? files.removeItem(at: fresh)
        // 가득 찬 디스크에서 실패했을 때 쓰다 만 것이 자리를 차지하지 않게 한다. 다 썼으면 이름이 바뀌어 여기에 없다.
        defer { try? files.removeItem(at: fresh) }
        try files.createDirectory(at: fresh, withIntermediateDirectories: false)
        var info = info
        (info.revision, info.lost) = try snapshot.write(to: fresh.appending(path: Self.documentName))
        let note = fresh.appending(path: Self.infoName)
        try JSONEncoder().encode(info).write(to: note)
        for url in [note, fresh] { Self.settle(url) }
        let old = numbers()
        try files.moveItem(at: fresh, to: folder.appending(path: String((old.max() ?? 0) + 1)))
        Self.settle(folder)
        for number in old { try? files.removeItem(at: folder.appending(path: String(number))) }
    }

    /// 주인이 없으면 이제부터 이 앱이 주인이다. 온전한 복구본이 없는 자리는 치운다.
    fileprivate func claim() -> RecoveryCopy? { Self.alone(in: folder.deletingLastPathComponent(), claimAlone) }

    private func claimAlone() -> RecoveryCopy? {
        guard hold() else { return nil }
        for number in numbers().sorted(by: >) {
            let own = folder.appending(path: String(number))
            let document = own.appending(path: Self.documentName)
            if let data = try? Data(contentsOf: own.appending(path: Self.infoName)), let info = try? JSONDecoder().decode(RecoveryInfo.self, from: data), FileManager.default.fileExists(atPath: document.path) {
                return RecoveryCopy(slot: self, info: info, document: document)
            }
        }
        try? FileManager.default.removeItem(at: folder)
        lock = nil
        return nil
    }

    private func numbers() -> [Int] {
        ((try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []).compactMap(Int.init)
    }

    /// 자리를 만들어 잠그거나 치우는 동안 다른 앱이 같은 일을 하지 않게 한다. 폴더를 만들고 잠그기 전이나 지우는 가운데의 자리는 주인이 없는 것처럼 보인다. 잠금은 저장소 폴더 자체에 걸어 따로 남는 파일이 없다.
    private static func alone<T>(in store: URL, _ work: () throws -> T) rethrows -> T {
        let descriptor = open(store.path, O_RDONLY | O_CLOEXEC)
        defer { if descriptor >= 0 { close(descriptor) } }
        if descriptor >= 0 { while flock(descriptor, LOCK_EX) != 0, errno == EINTR {} }
        return try work()
    }

    private func hold() -> Bool {
        if lock != nil { return true }
        let descriptor = open(folder.appending(path: "lock").path, O_RDWR | O_CREAT | O_CLOEXEC, 0o600)
        guard descriptor >= 0 else { return false }
        let handle = FileHandle(fileDescriptor: descriptor, closeOnDealloc: true)
        guard flock(descriptor, LOCK_EX | LOCK_NB) == 0 else { return false }
        lock = handle
        return true
    }

    /// 전원이 꺼져도 남도록 디스크까지 내린다. 이것을 못 하는 볼륨이어도 복구본은 쓴 것이다.
    private static func settle(_ url: URL) {
        let descriptor = open(url.path, O_RDONLY | O_CLOEXEC)
        guard descriptor >= 0 else { return }
        fsync(descriptor)
        close(descriptor)
    }
}
