import AppKit
import DesignSystem

/// 남은 복구본 가운데 무엇을 되살릴지 묻고, 고른 것을 연다.
@MainActor
enum RecoveryOffer {
    enum Answer {
        /// 고르지 않은 것은 두었다가 다음에 다시 묻는다.
        case restore([RecoveryCopy])
        case later
        /// 고르지 않은 것은 `later`처럼 둔다.
        case discard([RecoveryCopy])
    }

    /// 되살린 문서들을 준다.
    @discardableResult
    static func present(_ copies: [RecoveryCopy]) -> [HancomDocument] {
        guard !copies.isEmpty else { return [] }
        switch ask(copies) {
        case .later: return []
        case .discard(let chosen):
            for copy in chosen { do { try copy.slot.discard(copy) } catch { reportKept(copy, error) } }
            return []
        case .restore(let chosen):
            return chosen.compactMap { copy in
                do { return try open(copy) } catch {
                    // 되살리지 못한 복구본은 지우지 않는다.
                    if (error as? CocoaError)?.code != .userCancelled { report(copy, error) }
                    return nil
                }
            }
        }
    }

    private static func open(_ copy: RecoveryCopy) throws -> HancomDocument {
        let document = try HancomDocument(recovering: copy)
        let controller = NSDocumentController.shared
        // AppKit이 원본을 먼저 열어 두었으면 그 창을 갈음한다. 되살린 직후에 또 죽었으면 같은 파일의 창이 둘 이상이다.
        let old = copy.info.original.map { original in controller.documents.filter { $0.fileURL == original && !$0.isDocumentEdited } } ?? []
        controller.addDocument(document)
        document.makeWindowControllers()
        // 그 창이 있던 탭의 자리를 이어받는다.
        let new = document.windowControllers.first?.window
        if let place = old.first?.windowControllers.first?.window, let new { Tabs.replace(place, with: new) }
        // 뒤의 탭을 갈음했으면 뒤에 둔다.
        if new.map(Tabs.isShown) ?? true { show(document) }
        old.forEach { $0.close() }
        if !copy.info.lost.isEmpty {
            (document.windowControllers.first as? DocumentWindowController)?.warn(.recoveredWithLoss, lossNotice(copy.info.lost))
        }
        return document
    }

    /// 앞의 셋만 적는다. 컨트롤마다 하나씩이라 백 개가 넘기도 한다.
    static func lossNotice(_ lost: [String]) -> String {
        "복구본에 담지 못한 것이 있습니다: \(lost.prefix(3).joined(separator: ", "))\(lost.count > 3 ? " 외 \(lost.count - 3)개" : ""). 원본에는 남아 있을 수 있으니 다른 이름으로 저장해 견주어 보세요"
    }

    /// `보고서.hwpx — 5분 전`. 이름 없는 문서면 저장한 적이 없다고 덧붙인다. 긴 이름은 언제 것인지가 잘리지 않게 가운데를 줄인다.
    static func title(of copy: RecoveryCopy, now: Date = Date()) -> String {
        let style = Date.RelativeFormatStyle(presentation: .numeric, locale: Locale(identifier: "ko_KR"))
        let ago = now.timeIntervalSince(copy.info.written) < 60 ? "방금" : style.format(copy.info.written)
        let name = copy.info.name.count > 28 ? "\(copy.info.name.prefix(14))…\(copy.info.name.suffix(12))" : copy.info.name
        return "\(name) — \(ago)" + (copy.info.original == nil ? "(저장한 적 없음)" : "")
    }

    // MARK: 창. 시험은 띄우지 않고 이것들을 바꾼다.

    static var show: (HancomDocument) -> Void = { $0.showWindows() }

    static var report: (RecoveryCopy, any Error) -> Void = { copy, error in
        let alert = NSAlert()
        alert.messageText = "“\(copy.info.name)”을 되살리지 못했습니다"
        alert.informativeText = "\(error.localizedDescription)\n복구본은 지우지 않았습니다. 다음에 앱을 켤 때 다시 묻습니다."
        alert.runModal()
    }

    static var reportKept: (RecoveryCopy, any Error) -> Void = { copy, error in
        let alert = NSAlert()
        alert.messageText = "“\(copy.info.name)”의 복구본을 휴지통으로 보내지 못했습니다"
        alert.informativeText = "\(error.localizedDescription)\n복구본은 그대로 두었습니다. 다음에 앱을 켤 때 다시 묻습니다."
        alert.runModal()
    }

    static var ask: ([RecoveryCopy]) -> Answer = { copies in
        let question = RecoveryQuestion(copies)
        switch question.alert.runModal() {
        case .alertFirstButtonReturn: return .restore(question.chosen)
        case .alertThirdButtonReturn: return .discard(question.chosen)
        default: return .later
        }
    }
}

/// 무엇을 되살리거나 버릴지 묻는 창. 고른 것이 없으면 할 일도 없으므로 '나중에'만 켜져 있다.
@MainActor
final class RecoveryQuestion: NSObject {
    let alert = NSAlert()
    private(set) var boxes: [NSButton] = []
    private let copies: [RecoveryCopy]

    var chosen: [RecoveryCopy] { zip(copies, boxes).filter { $0.1.state == .on }.map(\.0) }

    init(_ copies: [RecoveryCopy]) {
        self.copies = copies
        super.init()
        boxes = copies.map { copy in
            let box = NSButton(checkboxWithTitle: RecoveryOffer.title(of: copy), target: self, action: #selector(changed))
            box.state = .on
            box.toolTip = copy.info.original?.path
            box.widthAnchor.constraint(lessThanOrEqualToConstant: 380).isActive = true
            return box
        }
        let list = column(boxes, spacing: Space.small)
        list.setFrameSize(list.fittingSize)
        alert.messageText = "저장하지 않은 문서가 남아 있습니다"
        alert.informativeText = "앱이 갑자기 끝나기 전에 고치던 내용입니다. 되살려도 원본은 저장할 때까지 바뀌지 않습니다. 고르지 않은 것은 다음에 다시 묻고, 버린 것은 휴지통에서 꺼낼 수 있습니다."
        alert.accessoryView = list
        alert.addButton(withTitle: "되살리기")
        // AppKit은 '취소'에만 Esc를 준다. 나중에 다시 물으므로 잃는 것이 없는 쪽이다.
        alert.addButton(withTitle: "나중에").keyEquivalent = "\u{1b}"
        alert.addButton(withTitle: "고른 것 버리기").hasDestructiveAction = true
    }

    @objc private func changed() { for index in [0, 2] { alert.buttons[index].isEnabled = !chosen.isEmpty } }
}
