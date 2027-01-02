import AppKit
import DesignSystem

/// 파일의 이름을 그 자리에서 고치는 칸. 확장자는 칸 밖에 옅게 두어 지울 수 없다. 놓일 자리와 쓸 수 있는 폭은 밖에서 준다.
///
/// Return과 ⇥는 바꾸고, 바꿀 수 없는 이름이면 고칠 수 있게 남는다. ⎋는 그만둔다. 바깥을 누르면 바꾸고, 바꿀 수 없으면 원래대로 둔다.
@MainActor
final class NameField: NSObject, NSTextFieldDelegate {
    let field = NSTextField()
    private let suffix: NSTextField
    /// 바꾼다. 바꾸지 못했으면 까닭을 말하고 거짓을 준다.
    private let commit: (String) -> Bool
    private let onEnd: (_ hadFocus: Bool) -> Void
    /// 글이 바뀌어 필요한 폭이 달라졌다.
    var onChange: () -> Void = {}
    private var isDone = false

    init(_ name: String, suffix: String, font: NSFont?, in holder: NSView, commit: @escaping (String) -> Bool, onEnd: @escaping (_ hadFocus: Bool) -> Void) {
        (self.suffix, self.commit, self.onEnd) = (NSTextField(labelWithString: suffix), commit, onEnd)
        super.init()
        (field.stringValue, field.font, field.textColor, field.backgroundColor) = (name, font, Palette.text, Palette.field)
        (field.isBordered, field.isBezeled, field.drawsBackground) = (false, false, true)
        field.cell?.isScrollable = true
        field.cell?.wraps = false
        (self.suffix.font, self.suffix.textColor) = (font, Palette.secondaryText)
        self.suffix.sizeToFit()
        field.setAccessibilityLabel("파일 이름")
        holder.addSubview(field)
        holder.addSubview(self.suffix)
    }

    /// 칸의 양쪽 여백과 커서의 자리
    private static let slack: CGFloat = 7

    /// 이름과 확장자가 모두 보이는 폭
    var wanted: CGFloat { max(60, Self.width(field.stringValue, field.font) + Self.slack) + 2 + suffix.frame.width }

    /// `line`에서 시작해 `room`을 넘지 않게 놓는다.
    func place(in line: CGRect, room: CGFloat) {
        let (width, room) = (Self.width(field.stringValue, field.font) + Self.slack, room - suffix.frame.width - 2)
        field.frame = CGRect(x: line.minX, y: line.minY, width: width <= room ? max(60, width) : Self.whole(field.stringValue, field.font, room), height: line.height)
        suffix.frame.origin = CGPoint(x: field.frame.maxX + 2, y: line.midY - suffix.frame.height / 2)
    }

    private static func width(_ text: String, _ font: NSFont?) -> CGFloat { (text as NSString).size(withAttributes: [.font: font ?? Typeface.body]).width.rounded(.up) }

    /// 다 들어가지 않는 글의 앞부분을 보일 때, 끝에 다음 글자의 조각이 보이지 않는 너비. 넘치는 글을 모두 고르면 왼쪽의 여백은 밀려 나가 없다.
    private static func whole(_ text: String, _ font: NSFont?, _ room: CGFloat) -> CGFloat {
        var shown = text
        while shown.count > 1, width(shown, font) > room { shown.removeLast() }
        return (shown as NSString).size(withAttributes: [.font: font ?? Typeface.body]).width.rounded(.down)
    }

    /// 모두 고른다. 편집을 한 번 끝냈다가 다시 시작하는데, 그것은 바깥을 누른 것이 아니다.
    func select() {
        field.delegate = nil
        field.selectText(nil)
        field.delegate = self
    }

    func controlTextDidChange(_ notification: Notification) { onChange() }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.cancelOperation(_:)): end()
        case #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.insertTab(_:)): finish(staysOnTrouble: true)
        default: return false
        }
        return true
    }

    func controlTextDidEndEditing(_ notification: Notification) { finish(staysOnTrouble: false) }

    private func finish(staysOnTrouble: Bool) {
        guard !isDone else { return }
        if commit(field.stringValue) || !staysOnTrouble { end() } else { select() }
    }

    /// 바깥을 눌렀거나 이 문서를 떠난다.
    func finish() { finish(staysOnTrouble: false) }

    /// 그만두고 거둔다.
    func end() {
        guard !isDone else { return }
        isDone = true
        let hadFocus = field.currentEditor() != nil
        field.removeFromSuperview()
        suffix.removeFromSuperview()
        onEnd(hadFocus)
    }
}
