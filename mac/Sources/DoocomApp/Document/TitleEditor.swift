import AppKit
import DesignSystem

/// 창의 제목을 그 자리에서 고치는 칸. 파일의 이름이 바뀐다. 확장자는 칸 밖에 두어 지울 수 없다.
///
/// macOS의 '이름 변경'은 작은 창을 띄우고 확장자까지 고치게 한다. 제목의 글자는 AppKit의 것이라 그 위에 칸을 얹고 잠시 감춘다. 제목을 찾지 못하면(전체 화면) macOS의 것을 쓴다.
@MainActor
final class TitleEditor: NSObject, NSTextFieldDelegate {
    private unowned let window: NSWindow
    private let document: NSDocument
    private let title: NSTextField
    let field = NSTextField()
    private let suffix: NSTextField
    private let name: String
    private let say: (String) -> Void
    private let finish: () -> Void
    private var isDone = false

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
        (self.window, self.document, self.title, self.say, self.finish) = (window, document, title, say, finish)
        name = url.deletingPathExtension().lastPathComponent
        suffix = NSTextField(labelWithString: url.pathExtension.isEmpty ? "" : ".\(url.pathExtension)")
        super.init()
        (field.stringValue, field.font, field.textColor, field.backgroundColor) = (Self.shown(name), title.font, Palette.text, Palette.field)
        (field.isBordered, field.isBezeled, field.drawsBackground) = (false, false, true)
        field.cell?.isScrollable = true
        field.cell?.wraps = false
        (suffix.font, suffix.textColor) = (title.font, Palette.secondaryText)
        field.setAccessibilityLabel("파일 이름")
        title.alphaValue = 0
        holder.addSubview(field)
        holder.addSubview(suffix)
        fit()
        select()
    }

    /// 모두 고르는 것도 편집을 한 번 끝냈다가 다시 시작한다. 그것은 바깥을 누른 것이 아니다.
    private func select() {
        field.delegate = nil
        field.selectText(nil)
        field.delegate = self
    }

    /// Finder는 이름의 빗금을 디스크에 쌍점으로 적는다.
    private static func shown(_ name: String) -> String { name.replacing(":", with: "/") }

    private func fit() {
        guard let holder = field.superview else { return }
        let place = title.convert(title.bounds, to: holder)
        suffix.sizeToFit()
        // 오른쪽의 단추들까지는 가지 않는다.
        let room = max(80, min(420, holder.bounds.maxX - place.minX - suffix.frame.width - 330))
        let width = (field.stringValue as NSString).size(withAttributes: [.font: field.font ?? Typeface.body]).width.rounded(.up) + 12
        field.frame = CGRect(x: place.minX - 2, y: place.minY - 1, width: min(max(60, width), room), height: place.height + 2)
        suffix.frame.origin = CGPoint(x: field.frame.maxX + 1, y: place.midY - suffix.frame.height / 2)
    }

    func controlTextDidChange(_ notification: Notification) { fit() }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.cancelOperation(_:)): end()
        case #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.insertTab(_:)): commit(staysOnTrouble: true)
        default: return false
        }
        return true
    }

    /// 바깥을 눌렀다. 바꿀 수 없는 이름이면 까닭을 말하고 원래대로 둔다.
    func controlTextDidEndEditing(_ notification: Notification) { commit(staysOnTrouble: false) }

    func commit(staysOnTrouble: Bool) {
        guard !isDone else { return }
        let typed = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines).replacing("/", with: ":")
        guard let url = document.fileURL, !typed.isEmpty, typed != name else { return end() }
        let new = url.deletingLastPathComponent().appending(path: suffix.stringValue.isEmpty ? typed : typed + suffix.stringValue)
        func isSame() -> Bool {
            // 대소문자만 바꾸면 같은 파일이 있다고 나온다.
            let key = URLResourceKey.fileResourceIdentifierKey
            let (a, b) = (try? url.resourceValues(forKeys: [key]).fileResourceIdentifier, try? new.resourceValues(forKeys: [key]).fileResourceIdentifier)
            return a != nil && a?.isEqual(b) == true
        }
        let trouble: String? = typed.hasPrefix(".") ? "파일 이름은 점으로 시작할 수 없습니다" : FileManager.default.fileExists(atPath: new.path) && !isSame() ? "“\(Self.shown(new.lastPathComponent))”이 이미 있습니다. 다른 이름을 입력하세요" : nil
        if let trouble {
            say(trouble)
            if staysOnTrouble { select() } else { end() }
            return
        }
        end()
        document.move(to: new) { [say] error in
            if let error { say("이름을 바꾸지 못했습니다: \(error.localizedDescription)") }
        }
    }

    private func end() {
        guard !isDone else { return }
        isDone = true
        title.alphaValue = 1
        let hadFocus = field.currentEditor() != nil
        field.removeFromSuperview()
        suffix.removeFromSuperview()
        if hadFocus { finish() }
        (window as? DocumentWindow)?.titleEditor = nil
    }
}
