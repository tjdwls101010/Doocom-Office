import AppKit

/// 누른 키를 명령으로. 두 단계 단축키의 첫 키를 기억한다.
struct ShortcutRecognizer {
    enum Answer: Equatable {
        case command(CommandID)
        /// 첫 키를 받았다. 상태줄에 보인다.
        case waiting(String)
        case cancelled
        /// 첫 키 뒤에 모르는 키가 왔다. 본문에 찍지 않는다.
        case unknown(String)
        /// 단축키가 아니다. 입력기에 넘긴다.
        case pass
    }

    var keymap: Keymap
    private var pending: [KeyStroke] = []

    /// 둘째 키를 기다리는가
    var isWaiting: Bool { !pending.isEmpty }

    init(keymap: Keymap) { self.keymap = keymap }

    /// `scopes`는 지금 듣는 것들이고 앞의 것이 이긴다.
    mutating func feed(_ event: NSEvent, in scopes: [ShortcutScope]) -> Answer {
        let stroke = KeyStroke(event)
        guard let first = pending.first else {
            if let command = scopes.lazy.compactMap({ [keymap] in keymap.command(for: Shortcut(strokes: [stroke], scope: $0)) }).first { return .command(command) }
            guard keymap.continues([stroke]) else { return .pass }
            pending = [stroke]
            return .waiting(stroke.text)
        }
        pending = []
        if stroke.code == KeyStroke.escape.code { return .cancelled }
        // 첫 키에서 누른 ⌃를 떼지 않은 채 쳐도 받는다.
        let bare = KeyStroke(code: stroke.code, modifiers: stroke.modifiers.subtracting(first.modifiers))
        let command = [stroke, bare].lazy.compactMap { [keymap] in keymap.command(for: Shortcut(strokes: [first, $0])) }.first
        return command.map(Answer.command) ?? .unknown(Shortcut(strokes: [first, bare]).text)
    }

    /// 다른 곳을 누르거나 창을 떠나면 기다리던 것을 잊는다.
    mutating func reset() { pending = [] }
}
