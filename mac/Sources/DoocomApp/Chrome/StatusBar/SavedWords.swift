import Foundation

/// 마지막 저장을 이르는 말. 자동으로 저장하지 않는 앱이라, 얼마나 오래 저장하지 않았는지가 보여야 한다.
enum SavedWords {
    private static let korean = Locale(identifier: "ko_KR")

    /// 초는 세지 않는다. 글을 쓰는 동안 눈가에서 숫자가 계속 바뀐다.
    static func tell(_ date: Date?, isEdited: Bool, now: Date = .now, calendar: Calendar = .current) -> String? {
        guard let date else { return nil }
        let seconds = now.timeIntervalSince(date)
        let when = switch seconds {
        case ..<60: "방금"
        case ..<3600: "\(Int(seconds / 60))분 전"
        case ..<86400: "\(Int(seconds / 3600))시간 전"
        default: calendar.component(.year, from: date) == calendar.component(.year, from: now) ? date.formatted(.dateTime.month(.abbreviated).day().locale(korean)) : date.formatted(.dateTime.year().month(.abbreviated).day().locale(korean))
        }
        return "\(when) 저장" + (isEdited ? " · 고친 내용 있음" : "")
    }

    static func exact(_ date: Date?) -> String? { date.map { "\($0.formatted(.dateTime.year().month(.abbreviated).day().hour().minute().locale(korean)))에 저장" } }
}
