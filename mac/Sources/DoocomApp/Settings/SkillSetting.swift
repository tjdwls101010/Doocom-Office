import AppKit
import DesignSystem
import DoocomKit

/// 설정의 '터미널' 묶음에서, 터미널의 AI에 두컴의 스킬을 설치하는 상자. 체크는 디스크에 있는 그대로다.
@MainActor
final class SkillSetting: NSView {
    private let links: SkillLinks
    private let isSettled: () -> Bool
    private lazy var box = CheckBox("터미널의 AI에 doocom 스킬 설치") { [weak self] in self?.turn($0) }
    private let notes = column([], spacing: Space.tiny)
    /// 이번에 하지 못한 것. 다시 누를 때까지 남는다.
    private var trouble: String?

    init(_ links: SkillLinks = .own, isSettled: @escaping () -> Bool = Openers.isSettled) {
        (self.links, self.isSettled) = (links, isSettled)
        super.init(frame: .zero)
        let stack = column([box, notes], spacing: Space.small)
        stack.pin(to: self)
        notes.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        // 켜 둔 채 터미널에서 지우거나 앱을 옮기고 돌아오기도 한다.
        NotificationCenter.default.addObserver(self, selector: #selector(renew), name: NSApplication.didBecomeActiveNotification, object: nil)
        renew()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window != nil { renew() }
    }

    private func turn(_ isOn: Bool) {
        trouble = nil
        // 옮길 자리에서 켠 앱은 끄기만 한다.
        let isOn = isOn && isReady
        do { try isOn ? links.install() : links.remove() } catch {
            let folder = (error as? SkillLinks.Trouble).map { ($0.folder.path as NSString).abbreviatingWithTildeInPath } ?? ""
            trouble = "\(folder) 폴더에 쓸 수 없어 스킬을 \(isOn ? "설치할" : "제거할") 수 없습니다. 폴더의 권한을 확인하세요."
        }
        renew()
        Announcer.say(trouble, from: self)
    }

    private var isReady: Bool { links.skill != nil && isSettled() }

    @objc private func renew() {
        let places = links.places
        // 하나를 잇지 못했으면 켜진 것으로 둔다. 섞인 값은 누를 때마다 다시 켜려 해, 이어진 것을 끌 길이 없다.
        box.show(links.isInstalled ?? (trouble == nil ? nil : true))
        // 모두 남의 것이거나 플러그인이면 켤 것이 없다.
        box.isEnabled = isReady ? places.contains(where: \.isOpen) : links.isInstalled != false
        notes.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for own in lines(places, isReady) {
            notes.addArrangedSubview(own)
            own.widthAnchor.constraint(equalTo: notes.widthAnchor).isActive = true
        }
    }

    private func lines(_ places: [SkillLinks.Place], _ isReady: Bool) -> [NSView] {
        func label(_ text: String, _ color: NSColor = Palette.secondaryText) -> Label {
            let own = Label(text, Typeface.label, color, wraps: true)
            own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            return own
        }
        if !isReady, links.isInstalled != true { return [label("앱을 응용 프로그램 폴더로 이동한 후 설치하세요.")] }
        if places.isEmpty { return [label("이 Mac에 Claude Code, Codex, Antigravity 중 하나가 있으면 설치할 수 있습니다.")] }
        var out: [NSView] = []
        let ours = places.filter(\.isOpen)
        if !ours.isEmpty {
            let tools = ours.flatMap(\.tools)
            if !tools.isEmpty { out.append(label("“한글로 보고서 써 줘”라고 요청하면 \(Self.named(tools)) 두컴으로 문서를 만듭니다.")) }
            out.append(label("설치 위치: " + ours.map { ($0.link.path as NSString).abbreviatingWithTildeInPath }.joined(separator: ", ")))
        }
        for own in places {
            let tools = own.tools.joined(separator: ", ")
            switch own.state {
            case .foreign:
                let show = ToolButton("Finder에서 보기", icon: nil, look: .menu) { _ in NSWorkspace.shared.activateFileViewerSelecting([own.link]) }
                show.takesFocus = true
                let told = Label("\(tools): 다른 doocom 스킬이 이미 있습니다.", Typeface.label, Palette.secondaryText)
                out.append(row([told, show, spacer()], spacing: Space.tiny))
            case .plugin: out.append(label("\(tools): 플러그인으로 설치되어 있습니다."))
            case .ours, .absent, .broken: break
            }
        }
        return out + (trouble.map { [label($0, Palette.danger)] } ?? [])
    }

    /// `Claude Code와 Codex가`. 세 이름은 읽는 소리가 모두 모음으로 끝난다.
    private static func named(_ tools: [String]) -> String { tools.joined(separator: tools.count == 2 ? "와 " : ", ") + "가" }
}
