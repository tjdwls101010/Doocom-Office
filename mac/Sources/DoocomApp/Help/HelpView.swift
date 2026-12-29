import AppKit
import DesignSystem
import DoocomKit

/// 도움말: 기능 찾기와 단축키 표
@MainActor
final class HelpView: Surface {
    let list: CommandList

    init(keymap: Keymap) {
        list = CommandList(keymap: keymap)
        super.init(Palette.panel)
        let box = TextBox("기능 찾기", placeholder: "기능 이름, 초성(ㅈㄱ), 영어로 찾기", icon: .symbol("magnifyingglass")) { [weak list] in list?.search($0) }
        let brand = Brand.current
        let tips = Label("본문에서 ⌘K를 누르면 모든 기능을 이름으로 검색하여 바로 실행합니다. ⌃N T처럼 두 번에 나눠 누르는 단축키는 첫 번째 키를 눌렀다 뗀 후 두 번째 키를 누릅니다. 단축키는 한글 입력 상태에서도 작동하며, 설정에서 변경할 수 있습니다.", Typeface.body, Palette.secondaryText, wraps: true)
        let notice = Label("\(brand.hancomNotice) \(brand.independenceNotice)", Typeface.label, Palette.secondaryText, wraps: true)
        for label in [tips, notice] { label.preferredMaxLayoutWidth = 520 }
        let stack = column([Label("단축키와 도움말", Typeface.title), tips, box, list, Hairline(), notice], spacing: Space.medium)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        // 내용은 제목 막대의 아래까지 깔린다.
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: 20), stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -16),
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 20), stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -20),
        ])
        for view in [box, list, notice, tips] as [NSView] { view.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        list.setContentHuggingPriority(.init(1), for: .vertical)
        setFrameSize(NSSize(width: 560, height: 640))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }
}
