import AppKit

// 앱 아이콘과 문서 아이콘을 그려 `iconutil`이 받는 `.iconset` 폴더 둘에 넣는다: icon <폴더>
//
// 로고는 앱과 같은 `Logo`가 그린다. 한컴의 파란 바탕과 글자 모양을 쓰지 않는다.

let folder = URL(filePath: CommandLine.arguments[1])
for (name, draw) in [("AppIcon", { Logo.square.draw(in: $0) }), ("Document", DocumentIcon.draw)] as [(String, (CGRect) -> Void)] {
    let set = folder.appending(path: "\(name).iconset")
    try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
    for points in [16, 32, 128, 256, 512] {
        for scale in [1, 2] {
            let pixels = points * scale
            let image = NSBitmapImageRep(
                bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
            )!
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
            draw(CGRect(x: 0, y: 0, width: pixels, height: pixels))
            let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
            try image.representation(using: .png, properties: [:])!.write(to: set.appending(path: name))
        }
    }
}

/// Finder에서 hwp와 hwpx 파일의 그림: 글줄이 있는 흰 종이의 오른쪽 아래에서 두컴의 잎이 크게 들어온다.
///
/// 목록에서는 16이나 32픽셀이라 흰 종이만으로는 다른 파일과 섞인다. 그래서 작을수록 잎이 커지고 글줄이 준다.
enum DocumentIcon {
    static func draw(in board: CGRect) {
        let size = board.width
        let fitted = fitted[Int(size)]
        let isSmall = fitted != nil
        let paper = fitted?.paper ?? CGRect(x: size * 0.14, y: size * 0.04, width: size * 0.72, height: size * 0.92)
        let fold = isSmall ? (paper.width * 0.26).rounded() : paper.width * 0.26
        let page = sheet(paper, fold: fold)
        NSGraphicsContext.saveGraphicsState()
        let shadow = NSShadow()
        shadow.shadowColor = .black.withAlphaComponent(0.32)
        shadow.shadowBlurRadius = max(1, size * 0.018)
        shadow.shadowOffset = NSSize(width: 0, height: -max(0.5, size * 0.008))
        shadow.set()
        NSColor.white.setFill()
        page.fill()
        NSGraphicsContext.restoreGraphicsState()

        NSGraphicsContext.saveGraphicsState()
        page.addClip()
        NSGradient(starting: color(0xFFFFFF), ending: color(0xF1F1F4))?.draw(in: page, angle: -90)
        if size > 16 { drawLines(in: paper, isSmall ? [0.40, 0.40] : [0.40, 0.40, 0.70, 0.70, 0.70], color(isSmall ? 0xB6B8C0 : 0xC2C4CB)) }
        drawLeaf(in: paper, width: paper.width * (isSmall ? 1.02 : 0.86), glyph: fitted?.glyph)
        NSGraphicsContext.restoreGraphicsState()

        let corner = NSBezierPath()
        corner.move(to: NSPoint(x: paper.maxX - fold, y: paper.maxY))
        corner.line(to: NSPoint(x: paper.maxX - fold, y: paper.maxY - fold * 0.82))
        corner.curve(to: NSPoint(x: paper.maxX - fold * 0.82, y: paper.maxY - fold), controlPoint: NSPoint(x: paper.maxX - fold, y: paper.maxY - fold))
        corner.line(to: NSPoint(x: paper.maxX, y: paper.maxY - fold))
        corner.close()
        color(0xD6D7DD).setFill()
        corner.fill()
    }

    /// 가장자리와 획이 픽셀에 걸치면 뭉개지는 크기의 종이와 '두'. 글자는 위에서부터 'ㄷ'의 가로와 세로와 가로, 가로획, 점이다.
    nonisolated(unsafe) private static let fitted: [Int: (paper: CGRect, glyph: NSBezierPath)] = [
        16: (CGRect(x: 2, y: 1, width: 12, height: 14), strokes([(6, 9, 6, 1), (6, 7, 1, 2), (6, 6, 6, 1), (5, 4, 8, 1)], dot: CGRect(x: 8, y: 2, width: 2, height: 1), isRound: false)),
        32: (CGRect(x: 4, y: 1, width: 24, height: 30), strokes([(12, 16, 11, 2), (12, 14, 2, 2), (12, 12, 11, 2), (10, 8, 15, 2)], dot: CGRect(x: 16, y: 4, width: 3, height: 3), isRound: true)),
    ]

    private static func strokes(_ all: [(CGFloat, CGFloat, CGFloat, CGFloat)], dot: CGRect, isRound: Bool) -> NSBezierPath {
        let path = NSBezierPath()
        for (x, y, width, height) in all { path.appendRect(CGRect(x: x, y: y, width: width, height: height)) }
        if isRound { path.appendRoundedRect(dot, xRadius: 1.2, yRadius: 1.2) } else { path.appendRect(dot) }
        return path
    }

    /// 오른쪽 위가 접힌 종이
    private static func sheet(_ own: CGRect, fold: CGFloat) -> NSBezierPath {
        let round = own.width * 0.06
        let path = NSBezierPath()
        path.move(to: NSPoint(x: own.minX + round, y: own.minY))
        path.line(to: NSPoint(x: own.maxX - round, y: own.minY))
        path.curve(to: NSPoint(x: own.maxX, y: own.minY + round), controlPoint: NSPoint(x: own.maxX, y: own.minY))
        path.line(to: NSPoint(x: own.maxX, y: own.maxY - fold))
        path.line(to: NSPoint(x: own.maxX - fold, y: own.maxY))
        path.line(to: NSPoint(x: own.minX + round, y: own.maxY))
        path.curve(to: NSPoint(x: own.minX, y: own.maxY - round), controlPoint: NSPoint(x: own.minX, y: own.maxY))
        path.line(to: NSPoint(x: own.minX, y: own.minY + round))
        path.curve(to: NSPoint(x: own.minX + round, y: own.minY), controlPoint: NSPoint(x: own.minX, y: own.minY))
        path.close()
        return path
    }

    /// 왼쪽 위에서 시작하는 글줄들. `widths`는 종이의 폭에 견준 길이다.
    private static func drawLines(in paper: CGRect, _ widths: [CGFloat], _ color: NSColor) {
        color.setFill()
        let height = max(1, paper.height * 0.03)
        for (index, width) in widths.enumerated() {
            let y = paper.maxY - paper.height * (0.15 + 0.088 * CGFloat(index)) - height / 2
            NSBezierPath(roundedRect: CGRect(x: paper.minX + paper.width * 0.13, y: y, width: paper.width * width, height: height), xRadius: height / 2, yRadius: height / 2).fill()
        }
    }

    /// 종이의 오른쪽과 아래로 조금 벗어나게 놓는다. 잎의 오른쪽 아래는 둥글어 흰 조각이 남으므로 거기까지 채운다.
    private static func drawLeaf(in paper: CGRect, width: CGFloat, glyph fitted: NSBezierPath?) {
        let place = CGRect(x: paper.maxX - width * 0.93, y: paper.minY - width * 0.09, width: width, height: width)
        let (body, glyph) = Logo.leaf(width: width, middle: CGPoint(x: place.midX, y: place.midY))
        let rest = CGRect(x: place.midX, y: paper.minY - 1, width: paper.maxX - place.midX + 1, height: place.maxY - width * 0.35 - paper.minY)
        NSGraphicsContext.saveGraphicsState()
        if let context = NSGraphicsContext.current?.cgContext {
            context.addPath(body.cgPath.union(CGPath(rect: rest, transform: nil)))
            context.clip()
        }
        NSGradient(starting: color(0xFF5257), ending: color(0xC4002F))?.draw(in: place, angle: -90)
        NSGraphicsContext.restoreGraphicsState()
        NSColor.white.setFill()
        (fitted ?? glyph).fill()
    }

    private static func color(_ hex: UInt32) -> NSColor { NSColor(srgbRed: CGFloat(hex >> 16 & 0xFF) / 255, green: CGFloat(hex >> 8 & 0xFF) / 255, blue: CGFloat(hex & 0xFF) / 255, alpha: 1) }
}

extension NSBezierPath {
    /// 이차 곡선
    fileprivate func curve(to end: NSPoint, controlPoint own: NSPoint) {
        let start = currentPoint
        func between(_ from: NSPoint) -> NSPoint { NSPoint(x: from.x + (own.x - from.x) * 2 / 3, y: from.y + (own.y - from.y) * 2 / 3) }
        curve(to: end, controlPoint1: between(start), controlPoint2: between(end))
    }
}
