import AppKit
import DesignSystem
import DoocomKit

@testable import DoocomApp

/// 창을 띄우지 않고 그린다. `DOOCOM_SCREENS`가 폴더를 가리키면 PNG로도 남긴다.
@MainActor
enum Screen {
    static let folder = ProcessInfo.processInfo.environment["DOOCOM_SCREENS"].map { URL(filePath: $0) }

    /// 뒤에 있는 창의 모습을 그리는 시험만 참으로 바꾼다.
    static var keepsActivity = false

    @discardableResult
    static func shoot(_ view: NSView, _ name: String, scale: CGFloat = 2) throws -> NSBitmapImageRep {
        view.layoutSubtreeIfNeeded()
        if !keepsActivity { Activity.isActive = { _ in true } }
        let size = view.bounds.size
        let image = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: Int(size.width * scale), pixelsHigh: Int(size.height * scale), bitsPerSample: 8, samplesPerPixel: 4,
            hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
        )!
        image.size = size
        view.cacheDisplay(in: view.bounds, to: image)
        if let folder {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try image.representation(using: .png, properties: [:])?.write(to: folder.appending(path: "\(name).png"))
        }
        return image
    }

    /// 보이는 것들 가운데 글이 잘리거나 형제끼리 겹친 곳
    static func faults(in root: NSView) -> [String] {
        root.layoutSubtreeIfNeeded()
        var out: [String] = []
        func name(_ view: NSView) -> String { "\(type(of: view)) “\((view as? NSButton)?.title ?? (view as? NSTextField)?.stringValue ?? view.accessibilityLabel() ?? "")”" }
        func walk(_ view: NSView) {
            guard !view.isHidden, view.frame.width > 0, view.frame.height > 0 else { return }
            if let label = view as? NSTextField, !label.isEditable, !label.stringValue.isEmpty, label.maximumNumberOfLines == 1, label.intrinsicContentSize.width > label.frame.width + 1 {
                out.append("잘린 글: \(name(label)) \(label.frame.width) < \(label.intrinsicContentSize.width)")
            }
            if let label = view as? NSTextField, !label.stringValue.isEmpty, label.frame.height < label.intrinsicContentSize.height - 1 { out.append("눌린 글: \(name(label)) 높이 \(label.frame.height)") }
            if view is NSButton, view.intrinsicContentSize.width > view.frame.width + 1 || view.intrinsicContentSize.height > view.frame.height + 1 { out.append("눌린 단추: \(name(view))") }
            // 스크롤 안의 것은 넘쳐도 된다.
            if view is NSScrollView { return }
            let shown = view.subviews.filter { !$0.isHidden && $0.frame.width > 0 && $0.frame.height > 0 && $0.alphaValue > 0 }
            for (index, one) in shown.enumerated() {
                if one is NSControl, !view.bounds.insetBy(dx: -1.5, dy: -1.5).contains(one.alignmentRect(forFrame: one.frame)) { out.append("밖으로 나감: \(name(one)) \(one.frame) / \(name(view)) \(view.bounds)") }
                for other in shown.dropFirst(index + 1) where one.alignmentRect(forFrame: one.frame).insetBy(dx: 1, dy: 1).intersects(other.alignmentRect(forFrame: other.frame).insetBy(dx: 1, dy: 1)) {
                    if one is NSControl || other is NSControl { out.append("겹침: \(name(one)) \(one.frame) × \(name(other)) \(other.frame)") }
                }
            }
            shown.forEach(walk)
        }
        walk(root)
        return out
    }

    static let appearances: [(String, NSAppearance.Name)] = [("light", .aqua), ("dark", .darkAqua)]
}

extension Bench {
    /// 그림으로 남길 창. `DOOCOM_SCREEN_DOCUMENT`가 문서를 가리키면 그것을, 아니면 시험용 보고서를 연다.
    static func shown(_ view: ViewOptions = ViewOptions(), size: CGSize, appearance: NSAppearance.Name = .aqua) throws -> Bench {
        let session = try ProcessInfo.processInfo.environment["DOOCOM_SCREEN_DOCUMENT"].map { try EngineSession(opening: URL(filePath: $0)) } ?? Report.make()
        let own = Bench(session, view: view)
        own.window.window?.title = "2026년 사업 추진 계획.hwpx"
        own.window.window?.appearance = NSAppearance(named: appearance)
        own.resize(size)
        return own
    }

    /// 제목 막대를 뺀 내용의 크기
    func resize(_ size: CGSize) {
        let bar = window.window.map { $0.frame.height - $0.contentLayoutRect.height } ?? 0
        window.window?.setContentSize(CGSize(width: size.width, height: size.height + bar))
        settle()
    }

    /// 배치를 끝내고, 목록이 줄을 만들 때까지 한 바퀴 돈다.
    func settle() {
        window.refreshNow()
        window.workspace.sidebar.reload()
        frame.layoutSubtreeIfNeeded()
        window.workspace.followScroll()
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
        frame.layoutSubtreeIfNeeded()
    }

    /// 제목 막대까지 든 창의 틀
    var frame: NSView { window.workspace.superview! }
}
