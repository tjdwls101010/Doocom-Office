import AppKit

/// 저도 글쇠를 받고 안에 든 단추도 받는 것
@MainActor
protocol HoldsStops {}

/// 사이드바와 속성 패널 안에서 Tab이 도는 차례
///
/// 창 전체의 차례는 만들지 않는다. 본문에서 Tab은 글자라 본문을 지나갈 수 없고, 판 사이는 '다음 영역으로'가 오간다.
@MainActor
enum FocusOrder {
    /// 보이는 것 가운데 글쇠를 받는 것들. 놓인 차례대로다.
    static func stops(in view: NSView) -> [NSView] {
        view.subviews.flatMap { own -> [NSView] in
            if own.isHidden { return [] }
            if own.canBecomeKeyView, own.acceptsFirstResponder, !(own is NSScrollView), !(own is NSClipView) { return [own] + (own is HoldsStops ? stops(in: own) : []) }
            return stops(in: own)
        }
    }

    /// 마지막 것 다음에 처음으로 돌아온다.
    static func link(_ view: NSView) {
        let all = stops(in: view)
        for (index, own) in all.enumerated() { own.nextKeyView = all[(index + 1) % all.count] }
    }

    /// 초점이 이 판 안에 있는가. 글 칸을 고치는 동안에는 창의 편집기가 초점을 갖는다.
    static func holds(_ panel: NSView, in window: NSWindow?) -> Bool {
        guard let responder = window?.firstResponder as? NSView else { return false }
        let own = (responder as? NSTextView)?.isFieldEditor == true ? (responder as? NSTextView)?.delegate as? NSView : responder
        return own?.isDescendant(of: panel) == true
    }
}
