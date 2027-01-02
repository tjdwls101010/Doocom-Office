import AppKit

/// 한 윈도우에 탭으로 묶인 문서 하나
struct OpenDocument: Equatable {
    /// 줄에 하나만 보인다. 앞의 것이 먼저다.
    enum Mark: Equatable {
        case working
        /// 두컴 AI가 고치고 아직 확인하지 않은 곳의 수
        case toCheck(Int)
        /// 다른 탭을 보는 동안 두컴 AI의 답이 끝났다.
        case news
        case unsaved

        var told: String {
            switch self {
            case .working: "두컴 AI가 일하는 중"
            case .toCheck(let count): "확인할 곳 \(count)개"
            case .news: "두컴 AI의 새 답"
            case .unsaved: "저장하지 않음"
            }
        }
    }

    let id: ObjectIdentifier
    /// 확장자를 뺀 이름
    var name: String
    var file: URL?
    var mark: Mark?
    /// 마지막으로 저장한 때와, 그 뒤로 고쳤는가
    var saved: Date?
    var isEdited = false
    /// 배포용, 읽기 전용, 암호 문서인 까닭
    var bound: String?
    /// 고치거나 저장할 수 없는가. 암호 문서는 고칠 수 있다.
    var isLocked = false
    /// 이름이 같은 다른 문서와 가릴 말
    var hint: String?

    /// 마우스를 올리면 나오는 말. 다른 탭의 저장한 때는 여기 말고 볼 곳이 없다.
    var detail: String {
        let when = SavedWords.exact(saved).map { $0 + (isEdited ? " · 고친 내용 있음" : "") }
        return [file.map { ($0.path as NSString).abbreviatingWithTildeInPath } ?? "아직 저장한 적이 없는 문서", bound, when, mark == .unsaved ? nil : mark?.told].compactMap { $0 }.joined(separator: "\n")
    }

    /// 이름이 같은 것끼리는 확장자를, 그것도 같으면 폴더의 이름을 붙인다.
    static func told(apart all: [OpenDocument]) -> [OpenDocument] {
        all.map { own in
            var own = own
            let twins = all.filter { $0.name == own.name && $0.id != own.id }
            guard !twins.isEmpty, let file = own.file else { return own }
            own.hint = twins.contains { $0.file?.pathExtension == file.pathExtension } ? file.deletingLastPathComponent().lastPathComponent : file.pathExtension
            return own
        }
    }
}
