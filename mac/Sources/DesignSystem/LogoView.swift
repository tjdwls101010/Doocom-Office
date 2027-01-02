import AppKit

/// 첫 화면과 '관하여' 창의 로고. 그림일 뿐이라 화면을 읽어 주는 기능은 지나친다. 이름은 바로 아래에 있다.
@MainActor
public final class LogoView: NSView {
    private let logo: Logo

    public init(_ logo: Logo, size: CGFloat = 56) {
        self.logo = logo
        super.init(frame: .zero)
        fixed(width: size, height: size)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    // 잎은 틀의 가장자리까지 차지 않는다. 왼쪽 끝을 아래의 이름과 맞춘다.
    public override func draw(_ dirtyRect: NSRect) { logo.draw(in: bounds.insetBy(dx: -5, dy: -5)) }
}
