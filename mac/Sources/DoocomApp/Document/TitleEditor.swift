import AppKit
import DesignSystem

/// 창의 제목을 그 자리에서 고치는 칸(`NameField`)을 제목 막대에 놓는 일.
///
/// macOS의 '이름 변경'은 작은 창을 띄우고 확장자까지 고치게 한다. 제목의 자리에 칸을 얹고, 그동안 제목은 AppKit이 거두게 한다. 글자만 투명하게 해 두면 AppKit이 다시 그릴 때 옛 이름이 칸의 뒤에 겹쳐 보인다. 제목을 찾지 못하면(전체 화면) macOS의 것을 쓴다.
@MainActor
final class TitleEditor: NSObject {
    private unowned let window: NSWindow
    /// 제목의 글이 있던 자리. 거둔 뒤에는 물을 수 없다.
    private let place: CGRect
    private let holder: NSView
    private(set) var name: NameField!
    var field: NSTextField { name.field }

    /// 제목을 그리는 AppKit의 글. 없을 수 있다.
    static func title(of window: NSWindow) -> NSTextField? {
        guard let content = window.contentView, let frame = content.superview, !window.title.isEmpty else { return nil }
        func search(_ view: NSView) -> NSTextField? {
            if view === content || view.isHidden { return nil }
            if let own = view as? NSTextField, own.stringValue == window.title { return own }
            for own in view.subviews { if let found = search(own) { return found } }
            return nil
        }
        return search(frame)
    }

    /// 제목 막대 전체. 제목을 담은 것은 제목만큼만 넓어, 거기에 넣으면 긴 이름이 잘린다.
    private static func holder(of title: NSView, in window: NSWindow) -> NSView? {
        var own = title.superview
        while let next = own?.superview, next !== window.contentView?.superview { own = next }
        return own
    }

    /// 고칠 수 없으면 `nil`이다.
    init?(_ window: NSWindow, _ document: NSDocument, say: @escaping (String) -> Void, finish: @escaping () -> Void) {
        guard let url = document.fileURL, let title = Self.title(of: window), let holder = Self.holder(of: title, in: window) else { return nil }
        (self.window, self.holder, place) = (window, holder, title.convert(title.bounds, to: holder))
        super.init()
        let file = FileRename(url)
        name = NameField(file.name, suffix: file.suffix, font: title.font, in: holder, commit: { [weak document] typed in
            guard let document, case .refused(let trouble) = file.rename(to: typed, now: document.fileURL, presenter: document, moved: { document.fileURL = $0 }) else { return true }
            say(trouble)
            return false
        }, onEnd: { [weak window] hadFocus in
            window?.titleVisibility = .visible
            // 다음에 그릴 때까지 제목이 없으면, 바로 또 고치려 할 때 자리를 찾지 못한다.
            window?.contentView?.superview?.layoutSubtreeIfNeeded()
            if hadFocus { finish() }
            (window as? DocumentWindow)?.titleEditor = nil
        })
        name.onChange = { [weak self] in self?.fit() }
        window.titleVisibility = .hidden
        fit()
        name.select()
    }

    private func fit() { name.place(in: CGRect(x: place.minX - 2, y: place.minY - 1, width: 0, height: place.height + 2), room: holder.bounds.maxX - place.minX - 60) }
}
