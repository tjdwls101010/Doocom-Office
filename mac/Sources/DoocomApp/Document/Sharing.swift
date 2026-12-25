import AppKit

/// 방금 고친 내용의 파일을 다른 앱에 넘긴다.
///
/// 표준 공유 메뉴를 쓰지 않는다. 자동 저장을 끈 문서에서는 고친 문서마다 저장 창을 띄우고, 그 창에서 이름을 바꾸면 옛 파일이 간다. 먼저 저장을 끝내고 그 파일을 넘긴다.
extension DocumentWindowController {
    /// 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var present: (URL, NSView, CGRect) -> Void = { NSSharingServicePicker(items: [$0]).show(relativeTo: $2, of: $1, preferredEdge: $1.isFlipped ? .maxY : .minY) }

    func share() {
        guard let document = document as? HancomDocument else { return }
        guard document.fileURL == nil || document.isDocumentEdited else { return handOver() }
        // 저장한 적이 없으면 저장 창이 먼저다. 잃는 것이 있거나 밖에서 바뀌었으면 거기서 묻는다.
        document.save(withDelegate: self, didSave: #selector(shareSaved(_:didSave:contextInfo:)), contextInfo: nil)
    }

    /// 취소했거나 저장하지 못했으면 넘기지 않는다. 까닭은 저장이 이미 알렸다.
    @objc private func shareSaved(_ document: NSDocument, didSave: Bool, contextInfo: UnsafeMutableRawPointer?) { if didSave { handOver() } }

    private func handOver() {
        guard let file = (document as? NSDocument)?.fileURL else { return }
        let anchor = shareAnchor
        Self.present(file, anchor.view, anchor.rect)
    }
}
