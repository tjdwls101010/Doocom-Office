import AppKit

/// 단추의 그림. 한글 고유의 기능은 SF Symbols에 없어 직접 그린다.
public enum Icon: Hashable, Sendable {
    case symbol(String)
    case ratio, spacing, clickHere, outline, spacingNarrower, spacingWider, ratioNarrower, ratioWider
    case splitCell, mergeCell, equalWidths, equalHeights, rowAbove, rowBelow, columnLeft, columnRight, deleteRow, deleteColumn
    case footnote, endnote, headerFooter, pageNumber, columns, section
    /// 개체와 본문의 관계: 어울림, 자리 차지, 글 앞으로, 글 뒤로
    case wrapSquare, wrapTopBottom, overText, behindText
    case styles, outlined, shadowed, characters, textToTable, tableToText
    /// 종이를 어떻게 보이는가: 쪽 맞춤, 1:1, 한 쪽, 두 쪽, 이어서 굴리기
    case fitPage, actualSize, onePage, twoPages, flowingPages

    /// `points`는 SF Symbols의 글자 크기다. 직접 그린 것은 같은 무게로 보이는 크기에 맞춘다.
    @MainActor
    public func image(points: CGFloat) -> NSImage {
        if case .symbol(let name) = self {
            let base = NSImage(systemSymbolName: name, accessibilityDescription: nil)
            let sized = base?.withSymbolConfiguration(.init(pointSize: points, weight: .regular))
            return sized ?? NSImage(size: NSSize(width: points, height: points))
        }
        let side = (points * 1.25).rounded()
        // 16칸짜리 모눈에 그린다.
        let image = NSImage(size: NSSize(width: side, height: side), flipped: true) { _ in
            guard let context = NSGraphicsContext.current?.cgContext else { return false }
            context.scaleBy(x: side / 16, y: side / 16)
            Drawing(line: 1.15 * 16 / side * max(1, points / 14)).draw(self)
            return true
        }
        image.isTemplate = true
        return image
    }

    public var exists: Bool {
        guard case .symbol(let name) = self else { return true }
        return NSImage(systemSymbolName: name, accessibilityDescription: nil) != nil
    }
}

/// 16칸 모눈 위의 그림. 색은 틀(template)이라 검정만 쓴다.
@MainActor
private struct Drawing {
    let line: CGFloat

    func draw(_ icon: Icon) {
        NSColor.black.setStroke()
        NSColor.black.setFill()
        switch icon {
        case .symbol: break
        case .ratio: letter("가", in: box(3, 0.5, 10, 10), stretch: 1.15); arrow(from: (7, 13.5), to: (1, 13.5)); arrow(from: (9, 13.5), to: (15, 13.5))
        case .ratioWider: letter("가", in: box(2, 0.5, 12, 10), stretch: 1.35); arrow(from: (7, 13.5), to: (1, 13.5)); arrow(from: (9, 13.5), to: (15, 13.5))
        case .ratioNarrower: letter("가", in: box(4.5, 0.5, 7, 10), stretch: 0.75); arrow(from: (1, 13.5), to: (6.5, 13.5)); arrow(from: (15, 13.5), to: (9.5, 13.5))
        case .spacing: pair(gap: 1.5); arrow(from: (7, 13.5), to: (1, 13.5)); arrow(from: (9, 13.5), to: (15, 13.5))
        case .spacingWider: pair(gap: 2.6); arrow(from: (7, 13.5), to: (1, 13.5)); arrow(from: (9, 13.5), to: (15, 13.5))
        case .spacingNarrower: pair(gap: 0); arrow(from: (1, 13.5), to: (6.5, 13.5)); arrow(from: (15, 13.5), to: (9.5, 13.5))
        case .clickHere:
            // 누름틀: 겹낫표 사이에서 깜박이는 커서
            stroke([(4.5, 2.5), (1.5, 2.5), (1.5, 13.5), (4.5, 13.5)])
            stroke([(11.5, 2.5), (14.5, 2.5), (14.5, 13.5), (11.5, 13.5)])
            stroke([(8, 5), (8, 11)]); stroke([(6.6, 5), (9.4, 5)]); stroke([(6.6, 11), (9.4, 11)])
        case .outline:
            for (row, indent) in [(3.0, 0.0), (8, 3), (13, 6)] {
                dot(1.8 + indent, row, 1.3)
                stroke([(5 + indent, row), (14.8, row)])
            }
        case .mergeCell: frame(); stroke([(8, 2), (8, 4.6)]); stroke([(8, 11.4), (8, 14)]); arrow(from: (3, 8), to: (7, 8)); arrow(from: (13, 8), to: (9, 8))
        case .splitCell: frame(); stroke([(8, 2), (8, 14)]); arrow(from: (7, 8), to: (3.2, 8)); arrow(from: (9, 8), to: (12.8, 8))
        case .equalWidths: frame(); stroke([(5.7, 2), (5.7, 14)]); stroke([(10.3, 2), (10.3, 14)]); fill(5.7, 2, 4.6, 12, 0.22)
        case .equalHeights: frame(); stroke([(1.5, 6), (14.5, 6)]); stroke([(1.5, 10), (14.5, 10)]); fill(1.5, 6, 13, 4, 0.22)
        case .rowAbove: rect(1.5, 8, 13, 6); stroke([(8, 8), (8, 14)]); plus(8, 3.6)
        case .rowBelow: rect(1.5, 2, 13, 6); stroke([(8, 2), (8, 8)]); plus(8, 12.4)
        case .columnLeft: rect(8, 1.5, 6, 13); stroke([(8, 8), (14, 8)]); plus(3.6, 8)
        case .columnRight: rect(2, 1.5, 6, 13); stroke([(2, 8), (8, 8)]); plus(12.4, 8)
        case .deleteRow: rect(1.5, 1.8, 13, 4); rect(1.5, 10.2, 13, 4); stroke([(4, 8), (12, 8)])
        case .deleteColumn: rect(1.8, 1.5, 4, 13); rect(10.2, 1.5, 4, 13); stroke([(8, 4), (8, 12)])
        case .footnote: page(); lines([4, 6.5]); stroke([(4, 9.5), (8, 9.5)]); text("1", 4.4, 10.2); stroke([(6.6, 12), (11.5, 12)])
        case .endnote: page(); text("i", 4.4, 2.6); stroke([(6.6, 4.4), (11.5, 4.4)]); text("ii", 4.2, 6.4); stroke([(7, 8.2), (11.5, 8.2)]); stroke([(4.4, 11.6), (11.5, 11.6)])
        case .headerFooter: page(); fill(3, 2, 10, 3, 0.35); fill(3, 11, 10, 3, 0.35); stroke([(3, 5), (13, 5)]); stroke([(3, 11), (13, 11)])
        case .pageNumber: page(); lines([4.5, 7]); text("1", 7.1, 9.2, size: 4.8)
        case .columns: page(); for y in [4.2, 6.6, 9, 11.4] { stroke([(4.4, y), (7.2, y)]); stroke([(8.8, y), (11.6, y)]) }
        case .section: page(); lines([4]); dash(y: 8); lines([12])
        // 제목, 소제목, 본문처럼 굵기가 다른 줄
        case .styles: box(1.5, 1.8, 13, 3.6).fill(); box(1.5, 7.2, 9.5, 2.2).fill(); textLine(11.6); textLine(14.2)
        case .outlined: letter("가", in: box(1, 1, 14, 13), stretch: 1, look: [.strokeWidth: 5])
        case .shadowed: letter("가", in: box(2.6, 2.6, 13, 12), stretch: 1, look: [.foregroundColor: NSColor.black.withAlphaComponent(0.35)]); letter("가", in: box(0.4, 0.4, 13, 12), stretch: 1)
        case .characters: frame(); letter("※", in: box(3.5, 3.5, 9, 8.5), stretch: 1)
        case .textToTable: for y in [4.0, 8, 12] { stroke([(0.8, y), (4.6, y)]) }; grid(7, 3.4)
        case .tableToText: grid(1, 3.4); for y in [4.0, 8, 12] { stroke([(11.4, y), (15.2, y)]) }
        // 글줄과 네모의 관계로 보인다. 앞뒤 순서의 겹친 판과 헷갈리지 않는다.
        case .wrapSquare: textLine(2); rect(1.5, 5, 6, 6); stroke([(10, 6), (14.5, 6)]); stroke([(10, 10), (14.5, 10)]); textLine(14)
        case .wrapTopBottom: textLine(2); rect(4.5, 5, 7, 6); textLine(14)
        case .overText: [2, 6, 10, 14].forEach(textLine); NSBezierPath(roundedRect: box(3, 3.4, 10, 9.2), xRadius: 1, yRadius: 1).fill()
        case .behindText: rect(3, 3.4, 10, 9.2); [2, 6, 10, 14].forEach(textLine)
        // 화면의 네 귀퉁이 안에 종이가 다 들어온다.
        case .fitPage:
            rect(5, 3.9, 6, 8.2)
            for (x, y) in [(1.0, 1.0), (15, 1), (1, 15), (15, 15)] as [(CGFloat, CGFloat)] {
                let (inX, inY) = (x < 8 ? x + 2.8 : x - 2.8, y < 8 ? y + 2.8 : y - 2.8)
                stroke([(inX, y), (x, y), (x, inY)])
            }
        case .actualSize: letter("1:1", in: box(0, 2.6, 16, 10.4), stretch: 1)
        case .onePage: rect(3.8, 2, 8.4, 12)
        case .twoPages: rect(0.9, 2.8, 6.4, 10.4); rect(8.7, 2.8, 6.4, 10.4)
        // 위 쪽의 아래와 아래 쪽의 위가 함께 보인다.
        case .flowingPages: stroke([(3.8, 1), (3.8, 6.2), (12.2, 6.2), (12.2, 1)]); stroke([(3.8, 15), (3.8, 9.8), (12.2, 9.8), (12.2, 15)])
        }
    }

    private func box(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat) -> CGRect { CGRect(x: x, y: y, width: width, height: height) }

    private func stroke(_ points: [(CGFloat, CGFloat)]) {
        let path = NSBezierPath()
        path.lineWidth = line
        (path.lineCapStyle, path.lineJoinStyle) = (.round, .round)
        for (index, point) in points.enumerated() {
            let point = NSPoint(x: point.0, y: point.1)
            if index == 0 { path.move(to: point) } else { path.line(to: point) }
        }
        path.stroke()
    }

    private func arrow(from: (CGFloat, CGFloat), to: (CGFloat, CGFloat)) {
        let way: CGFloat = to.0 > from.0 ? -1 : 1
        stroke([from, to])
        stroke([(to.0 + way * 1.8, to.1 - 1.8), to, (to.0 + way * 1.8, to.1 + 1.8)])
    }

    private func rect(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat) {
        let path = NSBezierPath(roundedRect: box(x, y, width, height), xRadius: 1, yRadius: 1)
        path.lineWidth = line
        path.stroke()
    }

    /// 가로 8, 세로 9의 작은 표
    private func grid(_ x: CGFloat, _ y: CGFloat) { rect(x, y, 8, 9.2); stroke([(x, y + 4.6), (x + 8, y + 4.6)]); stroke([(x + 4, y), (x + 4, y + 9.2)]) }
    private func frame() { rect(1.5, 2, 13, 12) }
    private func page() { rect(3, 1.2, 10, 13.6) }
    private func lines(_ rows: [CGFloat]) { for y in rows { stroke([(5, y), (11, y)]) } }
    private func textLine(_ y: CGFloat) { stroke([(1.5, y), (14.5, y)]) }
    private func plus(_ x: CGFloat, _ y: CGFloat) { stroke([(x - 2, y), (x + 2, y)]); stroke([(x, y - 2), (x, y + 2)]) }
    private func dot(_ x: CGFloat, _ y: CGFloat, _ radius: CGFloat) { NSBezierPath(ovalIn: box(x - radius, y - radius, radius * 2, radius * 2)).fill() }
    private func dash(y: CGFloat) { for x in stride(from: 1.2, to: 14, by: 3.6) { stroke([(x, y), (x + 1.8, y)]) } }

    private func fill(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat, _ alpha: CGFloat) {
        NSColor.black.withAlphaComponent(alpha).setFill()
        box(x, y, width, height).fill(using: .sourceOver)
        NSColor.black.setFill()
    }

    private func text(_ text: String, _ x: CGFloat, _ y: CGFloat, size: CGFloat = 4.2) {
        (text as NSString).draw(at: NSPoint(x: x, y: y - 0.6), withAttributes: [.font: NSFont.systemFont(ofSize: size, weight: .bold)])
    }

    private func pair(gap: CGFloat) {
        letter("가", in: box(0.6 - gap * 0.25, 1.2, 7.4 - gap * 0.4, 8.6), stretch: 0.95)
        letter("가", in: box(8 + gap * 0.65, 1.2, 7.4 - gap * 0.4, 8.6), stretch: 0.95)
    }

    /// 글자를 네모에 맞춰 가로로 늘이거나 줄여 그린다.
    private func letter(_ text: String, in rect: CGRect, stretch: CGFloat, look: [NSAttributedString.Key: Any] = [:]) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        let font = NSFont.systemFont(ofSize: rect.height, weight: .medium)
        let string = NSAttributedString(string: text, attributes: look.merging([.font: font]) { $1 })
        let size = string.size()
        context.saveGState()
        context.translateBy(x: rect.midX, y: rect.midY)
        context.scaleBy(x: stretch, y: 1)
        string.draw(at: NSPoint(x: -size.width / 2, y: -size.height / 2))
        context.restoreGState()
    }
}
