import AppKit
import DesignSystem
import DoocomKit

/// 단추와 칸이 일을 맡기는 곳. 문서 창이 맡고, 시험에서는 부른 것을 적어 두는 대역이 맡는다.
@MainActor
protocol CommandHost: AnyObject {
    var state: DocumentState { get }
    var keymap: Keymap { get }
    var fonts: FontCatalog { get }
    func perform(_ id: CommandID)
    func run(_ call: EngineCall)
    /// 도구의 칸에서 할 일을 마쳤다. 초점을 본문으로 돌린다.
    func returnToDocument()
}

extension CommandHost { func returnToDocument() {} }

/// 문서 창을 약하게 가리키는 맡김. 창이 화면의 부품을 갖고 부품이 다시 창을 가지면, 문서를 닫아도 창과 엔진이 메모리에 남는다.
@MainActor
final class HostLink: CommandHost {
    private weak var host: CommandHost?
    init(_ host: CommandHost) { self.host = host }

    var state: DocumentState { host?.state ?? DocumentState() }
    var keymap: Keymap { host?.keymap ?? Keymap() }
    var fonts: FontCatalog { host?.fonts ?? FontCatalog() }
    func perform(_ id: CommandID) { host?.perform(id) }
    func run(_ call: EngineCall) { host?.run(call) }
    func returnToDocument() { host?.returnToDocument() }
}

/// 이 Mac의 글꼴과 문서에 쓰인 글꼴
@MainActor
final class FontCatalog {
    private let session: EngineSession?
    private var drawn: [String: DrawnFont?] = [:]

    init(_ session: EngineSession? = nil) { self.session = session }

    /// 문서의 글꼴로 적은 글이 본문에서 보일 모습. 이 Mac에 없는 글꼴은 본문이 대신 쓰는 글꼴로 보인다.
    func look(_ family: String, for text: String, bold: Bool, size: CGFloat) -> [NSAttributedString.Key: Any] {
        let key = "\(family)|\(text.prefix(1))|\(bold)"
        let own = drawn[key] ?? session?.drawnFont(family, for: text, bold: bold)
        drawn[key] = .some(own)
        guard let own, let font = NSFont(name: own.name, size: size) else { return [.font: NSFont.systemFont(ofSize: size, weight: bold ? .bold : .regular)] }
        // 굵은 벌이 없는 글꼴은 본문처럼 획에 테두리를 덧그린다.
        return bold && !own.heavy ? [.font: font, .strokeWidth: -3] : [.font: font]
    }

    /// PostScript 이름을 사람이 아는 이름으로
    nonisolated static func title(_ name: String) -> String {
        guard let family = NSFont(name: name, size: 12)?.familyName else { return name }
        return NSFontManager.shared.localizedName(forFamily: family, face: nil)
    }

    private lazy var installed: [String] = {
        let manager = NSFontManager.shared
        let names = manager.availableFontFamilies.filter { !$0.hasPrefix(".") }.map { manager.localizedName(forFamily: $0, face: nil) }
        // 한글 이름이 앞에 온다.
        let isKorean = { (name: String) in name.unicodeScalars.first.map { (0xAC00...0xD7A3).contains($0.value) } ?? false }
        return names.sorted { a, b in isKorean(a) == isKorean(b) ? a.localizedStandardCompare(b) == .orderedAscending : isKorean(a) }
    }()

    /// 문서에 쓰인 것부터
    func families(usedIn state: DocumentState) -> [FontList.Family] {
        var used: [String] = []
        for name in [state.char.hangul("font")?.string] + state.styles.map(\.font) {
            if let name, !used.contains(name) { used.append(name) }
        }
        return used.map { FontList.Family($0, isInstalled: installed.contains($0)) } + installed.filter { !used.contains($0) }.map { FontList.Family($0) }
    }
}
