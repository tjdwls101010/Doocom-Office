import AppKit

/// 두컴의 로고: 잎과 그 안의 '두'. 원본 그림(1277×1231)의 좌표로 다시 그린 벡터다.
///
/// 앱과, 앱 묶음의 아이콘을 그리는 `mac/Icon/main.swift`가 함께 쓴다. 그 도구는 이 파일만 함께 컴파일하므로 다른 파일에 기대지 않는다.
public enum Logo: String, CaseIterable, Sendable {
    /// 정사각형을 가득 채운 '두'. Finder와 꺼져 있을 때의 Dock은 늘 이것이다.
    case square
    /// 잎 모양 그대로
    case leaf

    public var name: String { self == .square ? "정사각형" : "잎 모양" }

    /// 바탕과 글자의 색
    public enum Tint: String, CaseIterable, Sendable {
        case red, black, white

        public var name: String {
            switch self {
            case .red: "빨강"
            case .black: "검정"
            case .white: "흰색"
            }
        }

        fileprivate var body: (UInt32, UInt32) {
            switch self {
            case .red: (0xFF5257, 0xC4002F)
            case .black: (0x3A3A3D, 0x161618)
            case .white: (0xFFFFFF, 0xE8E8EB)
            }
        }
        /// 흰 바탕에서는 '두'가 붉다.
        fileprivate var glyph: UInt32 { self == .white ? 0xD4153A : 0xFFFFFF }
    }

    /// macOS의 아이콘 틀. 1024점의 가장자리 100점을 비운다.
    private static let board: CGFloat = 1024

    /// 로고를 `rect`에 채운다. 뒤집힌 화면에서도 바로 선다.
    public func draw(in rect: CGRect, _ tint: Tint = .red) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        let isFlipped = NSGraphicsContext.current?.isFlipped ?? false
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        context.translateBy(x: rect.minX, y: isFlipped ? rect.maxY : rect.minY)
        context.scaleBy(x: rect.width / Self.board, y: (isFlipped ? -1 : 1) * rect.height / Self.board)
        let body = NSGradient(starting: Self.color(tint.body.0), ending: Self.color(tint.body.1))
        // 16픽셀에서는 획이 픽셀에 걸쳐 흐려진다. 그 크기의 것은 픽셀에 맞춰 따로 둔다.
        let isTiny = abs(context.ctm.a) * Self.board < 24
        let (scale, shape): (CGFloat, NSBezierPath) = switch self {
        case .square: (0.92, NSBezierPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), xRadius: 186, yRadius: 186))
        case .leaf: (0.86, Self.placed(Self.shape, 0.86))
        }
        body?.draw(in: shape, angle: -100)
        if tint != .red {
            // 같은 밝기의 Dock과 설정 창에서 가장자리가 사라지지 않게 한다.
            Self.color(tint == .white ? 0x000000 : 0xFFFFFF).withAlphaComponent(tint == .white ? 0.14 : 0.2).setStroke()
            shape.lineWidth = 6
            shape.stroke()
        }
        Self.color(tint.glyph).setFill()
        (isTiny ? Self.tiny : Self.placed(Self.glyph, scale)).fill()
    }

    public func image(_ points: CGFloat, _ tint: Tint = .red) -> NSImage { NSImage(size: NSSize(width: points, height: points), flipped: false) { self.draw(in: $0, tint); return true } }

    /// 폭이 `width`이고 가운데가 `middle`인 잎과 그 안의 '두'의 길. 문서 아이콘처럼 로고가 다른 그림의 한 부분일 때 쓴다. 원본의 두 길은 가운데가 서로 달라 그대로 놓으면 글자가 치우친다.
    public static func leaf(width: CGFloat, middle: CGPoint) -> (body: NSBezierPath, glyph: NSBezierPath) {
        let move = NSAffineTransform()
        move.translateX(by: middle.x, yBy: middle.y)
        move.scale(by: width / shape.bounds.width)
        move.translateX(by: -board / 2, yBy: -board / 2)
        return (move.transform(placed(shape, 1)), move.transform(placed(glyph, 1)))
    }

    private static func color(_ hex: UInt32) -> NSColor {
        NSColor(srgbRed: CGFloat(hex >> 16 & 0xFF) / 255, green: CGFloat(hex >> 8 & 0xFF) / 255, blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
    }

    /// 원본의 점. 원본은 위에서 아래로 잰다.
    private static func at(_ x: CGFloat, _ y: CGFloat) -> NSPoint { NSPoint(x: x, y: 1231 - y) }

    /// '두'의 가운데를 그림판의 가운데에 맞춘다.
    private static func placed(_ path: NSBezierPath, _ scale: CGFloat) -> NSBezierPath {
        let move = NSAffineTransform()
        move.translateX(by: board / 2, yBy: board / 2)
        move.scale(by: scale)
        let middle = at(path === shape ? 618.5 : 636, path === shape ? 600 : 602.5)
        move.translateX(by: -middle.x, yBy: -middle.y)
        return move.transform(path)
    }

    /// 왼쪽 위와 오른쪽 아래가 크게 둥글고, 나머지 두 모서리는 작게 둥근 잎
    nonisolated(unsafe) private static let shape: NSBezierPath = {
        let path = NSBezierPath()
        path.move(to: at(720, 63))
        path.line(to: at(1090, 63))
        path.curve(to: at(1116, 88), controlPoint1: at(1106, 63), controlPoint2: at(1114, 72))
        path.curve(to: at(1129, 480), controlPoint1: at(1126, 200), controlPoint2: at(1129, 340))
        path.curve(to: at(520, 1137), controlPoint1: at(1129, 900), controlPoint2: at(960, 1137))
        path.line(to: at(150, 1131))
        path.curve(to: at(124, 1106), controlPoint1: at(132, 1130), controlPoint2: at(125, 1122))
        path.curve(to: at(108, 720), controlPoint1: at(112, 980), controlPoint2: at(108, 850))
        path.curve(to: at(720, 63), controlPoint1: at(108, 300), controlPoint2: at(270, 63))
        path.close()
        return path
    }()

    /// 왼쪽 아래만 둥근 'ㄷ', 가로획, 점
    nonisolated(unsafe) private static let glyph: NSBezierPath = {
        let path = NSBezierPath()
        path.move(to: at(412, 307))
        for point in [at(866, 307), at(866, 390), at(501, 390), at(501, 479), at(868, 479), at(868, 562), at(445, 562)] { path.line(to: point) }
        path.curve(to: at(412, 529), controlPoint1: at(426, 562), controlPoint2: at(412, 548))
        path.close()
        path.appendRect(CGRect(x: 333, y: 1231 - 723, width: 606, height: 93))
        path.appendOval(in: CGRect(x: 564, y: 1231 - 898, width: 134, height: 138))
        return path
    }()

    /// 16픽셀짜리 '두'. 위에서부터 'ㄷ'의 두 가로와 세로, 가로획, 점이다.
    nonisolated(unsafe) private static let tiny: NSBezierPath = {
        let path = NSBezierPath()
        let pixel = board / 16
        for (x, y, width, height) in [(5, 3, 6, 1), (5, 4, 1, 2), (5, 6, 6, 1), (4, 8, 8, 1), (7, 10, 2, 2)] as [(CGFloat, CGFloat, CGFloat, CGFloat)] {
            path.appendRect(CGRect(x: x * pixel, y: board - (y + height) * pixel, width: width * pixel, height: height * pixel))
        }
        return path
    }()
}
