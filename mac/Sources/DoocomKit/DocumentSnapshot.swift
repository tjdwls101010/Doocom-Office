import CDoocom
import Foundation

/// 한 순간의 문서. 세션과 달리 어느 스레드에서 써도 된다.
public final class DocumentSnapshot: @unchecked Sendable {
    fileprivate let raw: OpaquePointer

    fileprivate init(_ raw: OpaquePointer) { self.raw = raw }
    deinit { doocom_snapshot_free(raw) }

    /// 아무것도 없는 자리에 사본을 쓴다. `revision`은 되살릴 때 돌려줄 원본의 내용이고, `lost`는 사본에 담지 못한 것들이다.
    public func write(to url: URL) throws -> (revision: String, lost: [String]) {
        let answer = JSONValue(parsing: takeString(doocom_snapshot_write(raw, url.path)) ?? "")
        if let reason = answer["error"]?.string { throw EngineError(reason: reason) }
        return (answer["rev"]?.string ?? "", answer["lost"]?.array?.compactMap(\.string) ?? [])
    }
}

extension EngineSession {
    /// 지금 문서를 떼어 낸다. 조합 중인 글자는 빠지고 조합은 이어진다. 배치하지 못하는 문서면 `nil`이다.
    public func snapshot() -> DocumentSnapshot? { doocom_snapshot(raw).map(DocumentSnapshot.init) }

    /// 작업 기록에서 이 사본을 뜬 때보다 앞으로 가 있는가
    public func isBefore(_ own: DocumentSnapshot) -> Bool { doocom_is_before(raw, own.raw) }

    /// 앞서 떼어 낸 뒤에 저장했다. 같은 글이 방금 저장한 파일을 잇는 사본을 준다.
    public func following(_ own: DocumentSnapshot) -> DocumentSnapshot? { doocom_snapshot_following(own.raw, raw).map(DocumentSnapshot.init) }

    /// 사본에서 되살린다. 고친 상태로 열리고, 저장하면 `original`을 바꾼다. `revision`은 사본을 쓸 때 받은 것이다.
    public convenience init(recovering copy: URL, original: URL?, revision: String, password: String? = nil) throws {
        try self.init { doocom_recover(copy.path, password, original?.path, revision, $0, $1) }
    }
}
