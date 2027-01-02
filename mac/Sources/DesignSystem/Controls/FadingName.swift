import AppKit

/// 넘치면 끝이 흐려지는 이름. 말줄임표보다 글자가 몇 개 더 보인다. 가릴 말(`hint`)은 이름이 길어도 남는다.
@MainActor
public final class FadingName: NSView, ShowsAccent {
    private var (words, side, isStrong) = ("", "", false)
    /// 좁으면 덜 흐린다. 그대로 두면 좁은 탭에서 이름의 절반이 지워진다.
    private static func fade(_ width: CGFloat) -> CGFloat { min(20, width * 0.35) }

    public func show(_ text: String, _ side: String?, isStrong: Bool) {
        (words, self.side, self.isStrong) = (text, side ?? "", isStrong)
        needsDisplay = true
    }

    public override var isFlipped: Bool { true }

    public override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        // 쓰지 않는 윈도우에서는 한 걸음 물러난다.
        let name = NSAttributedString(string: words, attributes: [.font: isStrong ? Typeface.strong : Typeface.body, .foregroundColor: Activity.isActive(window) ? Palette.text : Palette.secondaryText])
        let hint = NSAttributedString(string: side, attributes: [.font: Typeface.label, .foregroundColor: Palette.secondaryText])
        let (size, side) = (name.size(), hint.size())
        // 가릴 말도 이름보다 길 수 있다. 절반까지만 준다.
        let kept = hint.length > 0 ? min(side.width, bounds.width / 2) + 6 : 0
        let room = min(size.width, bounds.width - kept)
        draw(name, size, CGRect(x: 0, y: 0, width: room, height: bounds.height), context)
        if kept > 0 { draw(hint, side, CGRect(x: room + 6, y: 0, width: kept - 6, height: bounds.height), context) }
    }

    private func draw(_ text: NSAttributedString, _ size: CGSize, _ rect: CGRect, _ context: CGContext) {
        context.saveGState()
        context.clip(to: rect)
        context.beginTransparencyLayer(auxiliaryInfo: nil)
        text.draw(at: CGPoint(x: rect.minX, y: ((bounds.height - size.height) / 2).rounded()))
        if size.width > rect.width + 0.5, let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceGray(), colors: [CGColor(gray: 0, alpha: 1), CGColor(gray: 0, alpha: 0)] as CFArray, locations: nil) {
            context.setBlendMode(.destinationIn)
            context.drawLinearGradient(gradient, start: CGPoint(x: rect.maxX - Self.fade(rect.width), y: 0), end: CGPoint(x: rect.maxX, y: 0), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
        }
        context.endTransparencyLayer()
        context.restoreGState()
    }
}
