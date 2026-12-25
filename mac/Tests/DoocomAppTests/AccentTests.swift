import AppKit
import Testing
@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 강조색, 쓰지 않는 창, 대비
@MainActor
@Suite(.serialized)
struct AccentTests {
    private static let looks: [NSAppearance.Name] = [.aqua, .darkAqua]
    private static let system: [(String, NSColor?)] = [("여러 색", nil), ("파랑", .systemBlue), ("보라", .systemPurple), ("분홍", .systemPink), ("빨강", .systemRed), ("주황", .systemOrange), ("노랑", .systemYellow), ("초록", .systemGreen), ("흑연", .systemGray)]

    private func choosing(_ color: NSColor?, _ work: () throws -> Void) rethrows {
        let before = Palette.systemAccent
        defer { Palette.systemAccent = before }
        nonisolated(unsafe) let color = color
        Palette.systemAccent = { color }
        try work()
    }

    @Test("고른 강조색이 무엇이든 그 색의 글자와 그 색 위의 글자가 읽힌다")
    func everySystemColorIsLegible() throws {
        for (name, color) in Self.system {
            try choosing(color) {
                for (look, raises) in Self.looks.flatMap({ [($0, false), ($0, true)] }) {
                    let raising = Palette.increasesContrast
                    defer { Palette.increasesContrast = raising }
                    Palette.increasesContrast = { raises }
                    let appearance = try #require(NSAppearance(named: look))
                    let own = { Palette.resolved($0, appearance) }
                    let (ink, fill, soft) = (own(Palette.accentInk), own(Palette.accent), own(Palette.accentSoft))
                    for back in [Palette.chrome, Palette.panel, Palette.field].map(own) {
                        #expect(Contrast.ratio(ink, back) >= 4.5, "\(name) \(look.rawValue)")
                        #expect(Contrast.ratio(ink, Contrast.over(soft, back)) >= 4.4, "\(name) \(look.rawValue) 옅은 면 위: \(Contrast.ratio(ink, Contrast.over(soft, back)))")
                    }
                    #expect(Contrast.ratio(own(Palette.onAccent), fill) >= 4.2, "\(name) \(look.rawValue) 위의 글자: \(Contrast.ratio(own(Palette.onAccent), fill))")
                    if let color { #expect(fill == own(color), "면은 고른 색 그대로다") }
                }
            }
        }
        // 색을 고르지 않았으면 앱의 파랑이다.
        choosing(nil) { #expect(NSAppearance(named: .aqua).map { Palette.resolved(Palette.accent, $0).hex } == "#296bdb") }
    }

    @Test("대비 증가에서는 보조 글자가 더 진하고, 색만으로 구별하지 않는다고 하면 켜진 것에 테두리가 생긴다")
    func raisedContrast() throws {
        let light = try #require(NSAppearance(named: .aqua))
        let back = Palette.resolved(Palette.chrome, light)
        let raising = Palette.increasesContrast
        defer { Palette.increasesContrast = raising }
        let ratios = [false, true].map { raises in
            Palette.increasesContrast = { raises }
            return Contrast.ratio(Palette.resolved(Palette.secondaryText, light), back)
        }
        #expect(ratios[1] > ratios[0] + 2, "\(ratios)")
        Palette.increasesContrast = { false }
        let marks = Activity.marksEdges
        defer { Activity.marksEdges = marks }
        func edge() throws -> CGFloat {
            let button = ToolButton("진하게", icon: nil, isToggle: true) { _ in }
            button.show(.on)
            let surface = Surface(Palette.chrome)
            surface.frame = CGRect(x: 0, y: 0, width: 40, height: 30)
            button.frame.origin = CGPoint(x: 6, y: 3)
            surface.addSubview(button)
            surface.appearance = light
            let image = try Screen.shoot(surface, "켜진 단추")
            return Contrast.ratio(try #require(image.colorAt(x: 38, y: 7)), try #require(image.colorAt(x: 38, y: 12)))
        }
        Activity.marksEdges = { false }
        #expect(try edge() < 1.1)
        Activity.marksEdges = { true }
        #expect(try edge() > 2)
    }

    @Test("옆에 띄운 창과 시트는 문서의 창과 함께 물러나고 돌아온다")
    func families() {
        let (document, side) = (NSWindow(), NSWindow())
        document.addChildWindow(side, ordered: .above)
        defer { document.removeChildWindow(side) }
        #expect(Activity.family(document).contains(side) && Activity.family(side).contains(document))
    }

    @Test("쓰지 않는 창에서는 켜짐과 고른 것과 기본 단추가 회색으로 물러난다")
    func restingWindow() throws {
        defer { (Screen.keepsActivity, Activity.isActive) = (false, { _ in true }) }
        Screen.keepsActivity = true
        /// 가장 짙은 색의 채도
        func vividness(_ view: NSView, _ size: CGSize, isActive: Bool) throws -> CGFloat {
            Activity.isActive = { _ in isActive }
            let surface = Surface(Palette.chrome)
            surface.frame = CGRect(origin: .zero, size: size)
            surface.addSubview(view)
            surface.appearance = NSAppearance(named: .aqua)
            let image = try Screen.shoot(surface, "물러남")
            return stride(from: 0, to: image.pixelsWide, by: 2).flatMap { x in stride(from: 0, to: image.pixelsHigh, by: 2).map { y in image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB)?.saturationComponent ?? 0 } }.max() ?? 0
        }
        let on = ToolButton("진하게", icon: .symbol("bold"), isToggle: true) { _ in }
        on.show(.on)
        let check = CheckBox("켬") { _ in }
        check.show(true)
        check.setFrameSize(check.intrinsicContentSize)
        let push = PushButton("설정", isPrimary: true) {}
        push.setFrameSize(push.intrinsicContentSize)
        for (view, size) in [(on, CGSize(width: 30, height: 26)), (check, CGSize(width: 60, height: 20)), (push, CGSize(width: 80, height: 28))] as [(NSView, CGSize)] {
            #expect(try vividness(view, size, isActive: true) > 0.5, "\(type(of: view))")
            #expect(try vividness(view, size, isActive: false) < 0.35, "\(type(of: view))")
        }
        for (name, look) in Screen.appearances {
            Activity.isActive = { _ in false }
            let bench = try Bench.shown(ViewOptions(sidebar: true, inspector: true), size: CGSize(width: 1240, height: 720), appearance: look)
            try bench.pick(.text(Report.body, 0, 5))
            Activity.isActive = { _ in false }
            bench.settle()
            try Screen.shoot(bench.frame, "창-뒤-\(name)")
        }
    }
}
