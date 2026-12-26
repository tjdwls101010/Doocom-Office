import AppKit
import DesignSystem
import DoocomKit

/// 앱에 관하여: 버전, 만든 사람, 소스와 문제를 알릴 곳
///
/// macOS의 '관하여' 창에는 단추를 둘 수 없고 글의 링크는 글쇠로 닿지 않는다.
@MainActor
final class AboutView: Surface {
    /// 시험은 브라우저와 메일을 열지 않고 `open`을 바꾼다.
    init(open: @escaping (URL) -> Void = { _ = NSWorkspace.shared.open($0) }) {
        super.init(Palette.panel)
        let brand = Brand.current
        func link(_ title: String, _ address: String, _ help: String? = nil) -> NSView {
            let own = PushButton(title) { URL(string: address).map(open) }
            own.toolTip = help ?? address
            return own
        }
        func line(_ name: String, _ views: [NSView]) -> NSView {
            let label = Label(name, Typeface.body, Palette.secondaryText)
            label.widthAnchor.constraint(equalToConstant: 64).isActive = true
            return row([label] + views, spacing: Space.small)
        }
        let notice = Label("\(brand.hancomNotice) \(brand.independenceNotice)", Typeface.label, Palette.secondaryText, wraps: true)
        notice.preferredMaxLayoutWidth = 352
        let stack = column([
            LogoView(.leaf, size: 72), Label(brand.name, Typeface.title), Label("버전 \(brand.version)", Typeface.body, Palette.secondaryText), Hairline(),
            line("만든 사람", [Label(brand.author, Typeface.strong), link("GitHub", brand.authorPage), link("이메일", "mailto:\(brand.authorEmail)", brand.authorEmail)]),
            line("소스", [link("저장소", brand.repository), link("문제 알리기", brand.repository + "/issues"), link("참여 방법", brand.repository + "/blob/main/CONTRIBUTING.md")]),
            line("라이선스", [link("MIT 또는 Apache-2.0", brand.repository + "/blob/main/README.md#%EB%9D%BC%EC%9D%B4%EC%84%A0%EC%8A%A4", "저장소의 라이선스 안내")]), Hairline(), notice,
        ], spacing: Space.medium)
        stack.setCustomSpacing(Space.small, after: stack.arrangedSubviews[1])
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: 12), stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 24), stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -24),
        ])
        for own in stack.arrangedSubviews where own is Hairline { own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        setFrameSize(NSSize(width: 400, height: stack.fittingSize.height + 36))
        FocusOrder.link(self)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }
}
