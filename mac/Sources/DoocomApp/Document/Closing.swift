import AppKit

/// 사람이 탭이나 윈도우를 닫는 일 하나. 저장을 다 물을 때까지 무엇을 하려던 것인지를 들고 간다. 저장할지 묻는 시트에 답하는 것은 글쇠나 단추를 누른 지 한참 뒤라, 그때는 ⌘W였는지 빨간 단추였는지 알 길이 없다.
///
/// 앱을 끝내는 것, 새 버전으로 다시 켜는 것(`Leaving`), 다른 윈도우로 갈음하는 것(`Tabs.replace`)은 여기를 지나지 않는다. 사람이 그 문서를 닫은 것이 아니다.
@MainActor
final class Closing {
    enum Meaning {
        /// 이 탭 하나
        case tab
        /// 이 문서만 남기고 다른 문서
        case otherTabs
        /// 탭을 모두 거느린 윈도우 전체
        case window
    }

    /// 저장할지 물을 문서들
    private let documents: [NSDocument]
    /// 문서가 없어 물을 것도 없는 구성원
    private let bare: [NSWindow]
    private let asker = CloseAsker()
    /// 아직 답을 듣고 있는 것들. 묻는 쪽을 붙들 곳이 여기뿐이다.
    private static var running: [Closing] = []

    /// 저장할지 하나씩 묻고, 하나라도 취소하거나 저장하지 못하면 아무것도 닫지 않는다. 같은 것을 벌써 묻고 있으면 그 문서를 앞으로 가져온다. 윈도우를 닫으며 한 문서를 묻는 동안에도 다른 탭 하나는 닫을 수 있다.
    static func start(_ meaning: Meaning, at window: NSWindow) {
        let all = Tabs.all(with: window)
        let targets = switch meaning {
        case .tab: [window]
        case .otherTabs: all.filter { $0 !== window && $0.windowController?.document != nil }
        case .window: all
        }
        let own = Closing(targets)
        if let other = running.first(where: { meaning == .tab ? $0.isAsking(own.documents.first) : $0.overlaps(own) }) { return other.asker.ask { _ in } }
        running.append(own)
        own.ask()
    }

    private init(_ targets: [NSWindow]) {
        documents = targets.compactMap { $0.windowController?.document as? NSDocument }
        bare = targets.filter { $0.windowController?.document == nil }
        asker.documents = { [documents] in documents.filter { !$0.windowControllers.isEmpty } }
    }

    private func isAsking(_ document: NSDocument?) -> Bool { document != nil && asker.asking === document }
    private func overlaps(_ other: Closing) -> Bool { documents.contains { own in other.documents.contains { $0 === own } } }

    private func ask() {
        asker.ask { [self] isAgreed in
            Self.running.removeAll { $0 === self }
            guard isAgreed else { return }
            asker.documents().forEach { $0.close() }
            for own in bare { if let controller = own.windowController { controller.close() } else { own.close() } }
        }
    }
}
