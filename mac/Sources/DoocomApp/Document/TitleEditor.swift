import AppKit
import DesignSystem

/// 창의 제목을 그 자리에서 고치는 칸. 파일의 이름이 바뀐다. 확장자는 칸 밖에 두어 지울 수 없다.
///
/// macOS의 '이름 변경'은 작은 창을 띄우고 확장자까지 고치게 한다. 제목의 자리에 칸을 얹고, 그동안 제목은 AppKit이 거두게 한다. 글자만 투명하게 해 두면 AppKit이 다시 그릴 때 옛 이름이 칸의 뒤에 겹쳐 보인다. 제목을 찾지 못하면(전체 화면) macOS의 것을 쓴다.
@MainActor
final class TitleEditor: NSObject, NSTextFieldDelegate {
    private unowned let window: NSWindow
    private let document: NSDocument
    /// 제목의 글이 있던 자리. 거둔 뒤에는 물을 수 없다.
    private let place: CGRect
    let field = NSTextField()
    private let suffix: NSTextField
    private let name: String
    /// 고치기 시작할 때의 그 파일. 그사이 밖에서 옮겨 가고 같은 자리에 남의 파일이 왔을 수 있다.
    private let origin: URL
    private let identity: (any NSObjectProtocol)?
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
        (self.window, self.document, self.say, self.finish) = (window, document, say, finish)
        place = title.convert(title.bounds, to: holder)
        name = url.deletingPathExtension().lastPathComponent
        (origin, identity) = (url, Self.identity(url))
        suffix = NSTextField(labelWithString: url.pathExtension.isEmpty ? "" : ".\(url.pathExtension)")
        super.init()
        (field.stringValue, field.font, field.textColor, field.backgroundColor) = (Self.shown(name), title.font, Palette.text, Palette.field)
        (field.isBordered, field.isBezeled, field.drawsBackground) = (false, false, true)
        field.cell?.isScrollable = true
        field.cell?.wraps = false
        (suffix.font, suffix.textColor) = (title.font, Palette.secondaryText)
        field.setAccessibilityLabel("파일 이름")
        window.titleVisibility = .hidden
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

    private static func identity(_ url: URL) -> (any NSObjectProtocol)? {
        // URL은 한 번 물은 값을 기억한다. 늘 지금 것을 본다.
        (try? URL(filePath: url.path).resourceValues(forKeys: [.fileResourceIdentifierKey]))?.fileResourceIdentifier
    }

    /// Finder는 이름의 빗금을 디스크에 쌍점으로 적는다.
    private static func shown(_ name: String) -> String { name.replacing(":", with: "/") }

    private func fit() {
        guard let holder = field.superview else { return }
        suffix.sizeToFit()
        // 오른쪽의 단추들까지는 가지 않는다.
        let room = max(80, holder.bounds.maxX - place.minX - suffix.frame.width - 330)
        let width = Self.width(field.stringValue, field.font) + 12
        field.frame = CGRect(x: place.minX - 2, y: place.minY - 1, width: width <= room ? max(60, width) : Self.whole(field.stringValue, field.font, room), height: place.height + 2)
        suffix.frame.origin = CGPoint(x: field.frame.maxX + 1, y: place.midY - suffix.frame.height / 2)
    }

    private static func width(_ text: String, _ font: NSFont?) -> CGFloat { (text as NSString).size(withAttributes: [.font: font ?? Typeface.body]).width.rounded(.up) }

    /// 다 들어가지 않는 글의 앞부분을 보일 때, 끝에 다음 글자의 조각이 보이지 않는 너비. 넘치는 글을 모두 고르면 왼쪽의 여백은 밀려 나가 없다.
    private static func whole(_ text: String, _ font: NSFont?, _ room: CGFloat) -> CGFloat {
        var shown = text
        while shown.count > 1, width(shown, font) > room { shown.removeLast() }
        return width(shown, font) - 1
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
        // 대소문자만 바꾸면 같은 파일이 있다고 나온다.
        let isSame = identity.map { $0.isEqual(Self.identity(new)) } ?? false
        let trouble: String? = if typed.hasPrefix(".") { "파일 이름은 점으로 시작할 수 없습니다" }
            else if url != origin || identity.map({ !$0.isEqual(Self.identity(url)) }) ?? true { "파일이 이동했거나 변경되어 이름을 변경하지 않았습니다" }
            else if FileManager.default.fileExists(atPath: new.path), !isSame { Self.taken(new) }
            else { nil }
        if let trouble {
            say(trouble)
            if staysOnTrouble { select() } else { end() }
            return
        }
        end()
        if let trouble = Self.move(document, from: url, to: new, isSame: isSame) { say(trouble) }
    }

    private static func taken(_ url: URL) -> String { "“\(shown(url.lastPathComponent))”이 이미 있습니다. 다른 이름을 입력하세요" }

    /// 옮기고, 못 했으면 까닭을 준다. `NSDocument.move`는 그사이 그 자리에 온 파일을 갈아 치운다. 있으면 실패하는 이름 바꾸기를 쓴다.
    private static func move(_ document: NSDocument, from old: URL, to new: URL, isSame: Bool) -> String? {
        var (trouble, failure): (String?, NSError?) = (nil, nil)
        let coordinator = NSFileCoordinator(filePresenter: document)
        coordinator.coordinate(writingItemAt: old, options: .forMoving, writingItemAt: new, options: [], error: &failure) { from, to in
            coordinator.item(at: from, willMoveTo: to)
            var code = renamex_np(from.path, to.path, isSame ? 0 : UInt32(RENAME_EXCL)) == 0 ? 0 : errno
            // 이 방법을 모르는 파일 시스템(서버, exFAT)에서는 Foundation의 것도 있는 파일을 덮지 않는다.
            if code == ENOTSUP || code == EINVAL { do { try FileManager.default.moveItem(at: from, to: to); code = 0 } catch { return trouble = "이름을 변경할 수 없습니다: \(error.localizedDescription)" } }
            guard code == 0 else { return trouble = code == EEXIST ? taken(to) : "이름을 변경할 수 없습니다: \(String(cString: strerror(code)))" }
            coordinator.item(at: from, didMoveTo: to)
            document.fileURL = to
        }
        return trouble ?? failure.map { "이름을 변경할 수 없습니다: \($0.localizedDescription)" }
    }

    private func end() {
        guard !isDone else { return }
        isDone = true
        window.titleVisibility = .visible
        // 다음에 그릴 때까지 제목이 없으면, 바로 또 고치려 할 때 자리를 찾지 못한다.
        window.contentView?.superview?.layoutSubtreeIfNeeded()
        let hadFocus = field.currentEditor() != nil
        field.removeFromSuperview()
        suffix.removeFromSuperview()
        if hadFocus { finish() }
        (window as? DocumentWindow)?.titleEditor = nil
    }
}
