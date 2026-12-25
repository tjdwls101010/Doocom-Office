import AppKit

// 앱 아이콘을 그려 `iconutil`이 받는 `.iconset` 폴더에 넣는다: icon <폴더>
//
// 먹색 바탕에 흰 종이와 글줄, 그리고 글자를 치고 있는 붉은 커서. 한컴의 파란 바탕과 글자 모양을 쓰지 않는다.

/// 1024점짜리 그림판에 그린다. macOS의 아이콘 틀은 가장자리 100점을 비우고 모서리를 둥글린 네모다.
func drawIcon() {
    func color(_ hex: UInt32, _ alpha: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: CGFloat(hex >> 16 & 0xFF) / 255, green: CGFloat(hex >> 8 & 0xFF) / 255, blue: CGFloat(hex & 0xFF) / 255, alpha: alpha)
    }
    func shadow(_ blur: CGFloat, _ down: CGFloat, _ alpha: CGFloat) {
        let own = NSShadow()
        (own.shadowBlurRadius, own.shadowOffset, own.shadowColor) = (blur, NSSize(width: 0, height: -down), .black.withAlphaComponent(alpha))
        own.set()
    }

    let body = NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 186, yRadius: 186)
    NSGraphicsContext.saveGraphicsState()
    shadow(24, 12, 0.35)
    color(0x1B2430).setFill()
    body.fill()
    NSGraphicsContext.restoreGraphicsState()
    NSGradient(starting: color(0x33425A), ending: color(0x141B26))?.draw(in: body, angle: -90)

    // 오른쪽 위를 접은 종이
    let (page, fold) = (NSRect(x: 292, y: 214, width: 440, height: 596), 116.0)
    let paper = NSBezierPath()
    paper.move(to: NSPoint(x: page.minX + 28, y: page.minY))
    paper.appendArc(from: NSPoint(x: page.maxX, y: page.minY), to: NSPoint(x: page.maxX, y: page.maxY), radius: 28)
    paper.line(to: NSPoint(x: page.maxX, y: page.maxY - fold))
    paper.line(to: NSPoint(x: page.maxX - fold, y: page.maxY))
    paper.appendArc(from: NSPoint(x: page.minX, y: page.maxY), to: NSPoint(x: page.minX, y: page.minY), radius: 28)
    paper.appendArc(from: NSPoint(x: page.minX, y: page.minY), to: NSPoint(x: page.maxX, y: page.minY), radius: 28)
    paper.close()
    NSGraphicsContext.saveGraphicsState()
    shadow(40, 16, 0.4)
    color(0xFBFAF7).setFill()
    paper.fill()
    NSGraphicsContext.restoreGraphicsState()
    let corner = NSBezierPath()
    corner.move(to: NSPoint(x: page.maxX - fold, y: page.maxY))
    corner.line(to: NSPoint(x: page.maxX, y: page.maxY - fold))
    corner.line(to: NSPoint(x: page.maxX - fold + 20, y: page.maxY - fold))
    corner.appendArc(from: NSPoint(x: page.maxX - fold, y: page.maxY - fold), to: NSPoint(x: page.maxX - fold, y: page.maxY), radius: 20)
    corner.close()
    color(0xD5D2C8).setFill()
    corner.fill()

    // 글줄. 가운데 줄에서 글자를 치고 있다.
    func line(_ y: CGFloat, _ width: CGFloat, _ tint: NSColor) {
        tint.setFill()
        NSBezierPath(roundedRect: NSRect(x: 352, y: y, width: width, height: 34), xRadius: 17, yRadius: 17).fill()
    }
    line(646, 176, color(0x2B3547))
    line(546, 320, color(0xB9BDC6))
    line(446, 178, color(0xB9BDC6))
    line(346, 320, color(0xE3E4E7))
    color(0xF0533D).setFill()
    NSBezierPath(roundedRect: NSRect(x: 556, y: 410, width: 26, height: 106), xRadius: 13, yRadius: 13).fill()
}

let folder = URL(filePath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let pixels = points * scale
        let image = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
        )!
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
        NSGraphicsContext.current?.cgContext.scaleBy(x: CGFloat(pixels) / 1024, y: CGFloat(pixels) / 1024)
        drawIcon()
        let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
        try image.representation(using: .png, properties: [:])!.write(to: folder.appending(path: name))
    }
}
