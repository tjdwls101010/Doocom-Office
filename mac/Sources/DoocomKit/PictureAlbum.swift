import CDoocom
import Foundation

/// 문서나 개체 하나에 든 그림들. 떼어 낸 것이라 뒤에 문서를 고쳐도 그대로다. 어느 스레드에서 써도 되고, 한 번에 하나씩만 한다.
public final class PictureAlbum: @unchecked Sendable {
    public struct Picture: Decodable, Sendable {
        /// 놓인 개체의 주소. 묶음 안의 그림이면 그 묶음이다.
        public let at: String
        /// 확장자와 같은 형식의 이름
        public let format: String
        /// Mac의 다른 앱이 열지 못하는 옛 그림(WMF, EMF)인가
        public let drawn: Bool
        /// 문서의 이름에서 만든 파일 이름과, PNG로 그려 저장할 때의 이름
        public let name: String
        public let drawnName: String
        /// Mac에서 열리는 파일로 저장할 때의 이름
        public var openableName: String { drawn ? drawnName : name }
    }

    public struct Skipped: Decodable, Sendable {
        public let at: String
        public let reason: String
    }

    public let pictures: [Picture]
    public let skipped: [Skipped]
    private let raw: OpaquePointer
    private let document: String
    private let lock = NSLock()

    fileprivate init(_ raw: OpaquePointer, document: String) {
        struct Told: Decodable { let pictures: [Picture], skipped: [Skipped] }
        let told = JSONValue(parsing: takeString(doocom_album_told(raw, document)) ?? "").decoded(Told.self)
        (self.raw, self.document, pictures, skipped) = (raw, document, told?.pictures ?? [], told?.skipped ?? [])
    }

    deinit { doocom_album_free(raw) }

    /// Mac에서 열리는 꼴로 폴더에 둔다. 있던 파일은 덮지 않는다. 옛 그림을 그리지 못해 원본으로 두었으면 참이다.
    public func put(_ index: Int, in folder: URL) throws -> Bool {
        guard pictures.indices.contains(index) else { throw EngineError(reason: "해당 그림이 없다") }
        var kept = false
        if let reason = lock.withLock({ takeString(doocom_album_put(raw, UInt(index), folder.path, document.replacing("/", with: ":"), &kept)) }) { throw EngineError(reason: reason) }
        return kept
    }

    /// 원본 그대로 쓴다. `asPNG`면 옛 그림을 그려 PNG로 만든다. 있던 파일은 덮는다.
    public func save(_ index: Int, asPNG: Bool = false, to url: URL) throws {
        guard pictures.indices.contains(index) else { throw EngineError(reason: "해당 그림이 없다") }
        if let reason = lock.withLock({ takeString(doocom_album_save(raw, UInt(index), asPNG, url.path)) }) { throw EngineError(reason: reason) }
    }
}

/// 고른 개체에서 그림을 꺼낼 수 있는가
public enum PickedPicture: Equatable, Sendable {
    case none
    /// 꺼낼 수 있는 그림의 수. 묶음이면 여럿일 수 있다.
    case found(Int)
    /// 그림이지만 꺼낼 내용이 없다. 그 까닭
    case empty(String)
}

extension EngineSession {
    /// 문서의 모든 그림. `object`를 주면 그 그림이나 묶음의 것만이다. `document`는 파일 이름의 앞에 붙는다.
    public func album(of object: String? = nil, document: String) throws -> PictureAlbum {
        var error: UnsafeMutablePointer<CChar>?
        guard let own = doocom_album(raw, object, &error) else { throw EngineError(reason: takeString(error) ?? "그림을 꺼내는 중 내부 오류가 발생했다") }
        return PictureAlbum(own, document: document)
    }

    /// 커서가 움직일 때마다 물어도 된다. 그림의 내용은 처음 한 번만 풀어 본다.
    public func picture(in object: String) -> PickedPicture {
        struct Told: Decodable { let count: Int, reason: String? }
        guard let own = ask("pictures_in", ["object": .string(object)], as: Told.self) else { return .none }
        return own.count > 0 ? .found(own.count) : own.reason.map { .empty(Wording.forPeople($0)) } ?? .none
    }
}
