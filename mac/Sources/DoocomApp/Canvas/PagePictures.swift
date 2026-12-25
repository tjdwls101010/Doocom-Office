import AppKit

/// 쪽을 작게 그린 그림들. 모든 쪽 보기와 사이드바의 쪽 목록이 나눠 쓴다.
@MainActor
final class PagePictures {
    private weak var source: SidebarSource?
    private var known: [Int: CGImage] = [:]
    /// 기억할 그림의 크기를 모두 더한 것(바이트). 넘으면 지금 보는 데서 먼 것부터 버린다.
    private static let room = 96 << 20
    /// 지금 화면에 보이는 쪽들. 한도를 넘어도 버리지 않는다. 버리면 다시 그리고, 그러느라 옆의 것을 버리기를 끝없이 되풀이한다.
    var visible: Set<Int> = []

    init(source: SidebarSource) { self.source = source }

    func forget() { known = [:] }

    /// 그려 둔 그림. 확대하는 동안에는 크기가 맞지 않는 것이라도 빈 종이보다 낫다.
    func drawn(_ page: Int) -> CGImage? { known[page] }

    func isSharp(_ page: Int, width: Int) -> Bool { (known[page]?.width ?? 0) >= width }

    /// 화면의 점 `width`개 너비로 그려 기억한다.
    @discardableResult
    func make(_ page: Int, width: Int) -> CGImage? {
        guard let source, case let size = source.pageSize(page), size.width > 0, size.height > 0, width > 0 else { return nil }
        let scale = CGFloat(width) / size.width
        let height = max(1, Int((size.height * scale).rounded()))
        guard let space = CGColorSpace(name: CGColorSpace.sRGB), let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return nil }
        context.setFillColor(.white)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        // 엔진은 위에서 아래로 그린다.
        context.translateBy(x: 0, y: CGFloat(height))
        context.scaleBy(x: scale, y: -scale)
        source.drawPage(page, in: context)
        guard let image = context.makeImage() else { return nil }
        known[page] = image
        trim(around: page)
        return image
    }

    private func trim(around page: Int) {
        var bytes = known.values.reduce(0) { $0 + $1.bytesPerRow * $1.height }
        guard bytes > Self.room else { return }
        for far in known.keys.sorted(by: { abs($0 - page) > abs($1 - page) }) where bytes > Self.room && far != page && !visible.contains(far) {
            bytes -= known.removeValue(forKey: far).map { $0.bytesPerRow * $0.height } ?? 0
        }
    }

    /// 위아래가 뒤집힌 화면의 네모에 바르게 놓는다.
    static func put(_ image: CGImage, in rect: CGRect, _ context: CGContext) {
        context.saveGState()
        context.translateBy(x: rect.minX, y: rect.maxY)
        context.scaleBy(x: 1, y: -1)
        context.interpolationQuality = .high
        context.draw(image, in: CGRect(origin: .zero, size: rect.size))
        context.restoreGState()
    }
}
