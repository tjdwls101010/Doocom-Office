import AppKit

// 앱 아이콘을 그려 `iconutil`이 받는 `.iconset` 폴더에 넣는다: icon <폴더>
//
// 그림은 앱과 같은 `Logo`가 그린다. 한컴의 파란 바탕과 글자 모양을 쓰지 않는다.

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
        Logo.square.draw(in: CGRect(x: 0, y: 0, width: pixels, height: pixels))
        let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
        try image.representation(using: .png, properties: [:])!.write(to: folder.appending(path: name))
    }
}
