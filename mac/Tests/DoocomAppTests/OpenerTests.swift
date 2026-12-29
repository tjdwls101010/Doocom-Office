import AppKit
import Testing

@testable import DesignSystem
@testable import DoocomApp

/// hwp와 hwpx를 여는 앱. macOS 대신 형식마다의 앱을 적어 두는 가짜를 넣는다. 이 Mac의 기본 앱은 바꾸지 않는다.
@MainActor
@Suite(.serialized)
struct OpenerTests {
    private final class Fake: OpenerSystem {
        var now: [String: String]
        /// 이 Mac에 있는 앱들
        var apps: Set<String> = [ours, "viewer", "hop"]
        var refuses: String?
        var fails: Set<String> = []
        /// 바꾸기는 했는데 오류로 답하거나, 답하는 사이에 할 일
        var stumbles: Set<String> = []
        var during: () -> Void = {}
        private(set) var asked: [String] = []
        init(_ now: [String: String]) { self.now = now }

        func types() -> [String] { ["a.hwp", "b.hwp", "a.hwpx", "b.hwpx"] }
        func opener(of type: String) -> URL? { now[type].map(place) }
        func identifier(of app: URL) -> String? { app.deletingPathExtension().lastPathComponent }
        func app(_ identifier: String) -> URL? { apps.contains(identifier) ? place(identifier) : nil }
        func place(_ name: String) -> URL { URL(filePath: "/Applications/\(name).app") }
        func set(_ app: URL, for type: String) async throws {
            asked.append(type)
            if type == refuses { throw CocoaError(.userCancelled) }
            if fails.contains(type) { throw CocoaError(.featureUnsupported) }
            now[type] = identifier(of: app)
            during()
            if stumbles.contains(type) { throw CocoaError(.featureUnsupported) }
        }
    }

    private static let ours = "doocom"
    private static func all(_ app: String) -> [String: String] { ["a.hwp": app, "b.hwp": app, "a.hwpx": app, "b.hwpx": app] }

    private func make(_ now: [String: String], store: UserDefaults? = nil) -> (Openers, Fake) {
        let system = Fake(now)
        return (Openers(system, store: store, own: .init(identifier: Self.ours, url: system.place(Self.ours))), system)
    }

    private func settled(_ isSettled: Bool = true, _ act: () async throws -> Void) async rethrows {
        let old = Openers.isSettled
        defer { Openers.isSettled = old }
        Openers.isSettled = { isSettled }
        try await act()
    }

    @Test("모두 같은 앱일 때만 그 앱이라고 한다. 하나라도 다르거나 비었으면 여러 개다")
    func reading() {
        #expect(make(Self.all("doocom")).0.now == .ours)
        #expect(make([:]).0.now == .none)
        #expect(make(Self.all("viewer")).0.now == .other(.init(identifier: "viewer", url: URL(filePath: "/Applications/viewer.app"))))
        #expect(make(Self.all("viewer").merging(["b.hwpx": "doocom"]) { $1 }).0.now == .mixed)
        #expect(make(["a.hwp": "doocom"]).0.now == .mixed)
    }

    @Test("모든 형식을 바꾸고, 앱을 다시 켜도 형식마다 전의 앱으로 되돌린다")
    func takeAndGiveBack() async throws {
        let name = "doocom-openers-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        try await settled {
            let was = Self.all("viewer").merging(["b.hwpx": "hop"]) { $1 }
            let (own, system) = make(was, store: store)
            #expect(own.former == nil)
            await own.take()
            #expect(own.now == .ours && system.now == Self.all("doocom") && own.former == "전의 앱")
            // 다시 눌러도 우리를 전의 앱으로 적지 않는다.
            await own.take()
            #expect(system.asked.count == 4)
            let next = Openers(system, store: store, own: own.own)
            #expect(next.former == "전의 앱")
            await next.giveBack()
            #expect(system.now == was && next.now == .mixed && next.former == nil)
        }
    }

    @Test("그사이 Finder에서 고른 것은 되돌리기가 덮지 않고, 전의 앱이 지워졌으면 되돌리지 않는다")
    func changedOutside() async {
        await settled {
            let (own, system) = make(Self.all("viewer"))
            await own.take()
            #expect(own.former == "viewer")
            system.now["a.hwp"] = "hop"
            own.refresh()
            #expect(own.now == .mixed)
            await own.giveBack()
            #expect(system.now == Self.all("viewer").merging(["a.hwp": "hop"]) { $1 })
            let (gone, other) = make(Self.all("viewer"))
            await gone.take()
            other.apps.remove("viewer")
            #expect(gone.former == nil)
            // 둘 가운데 하나만 지워졌으면 남은 쪽으로 되돌린다.
            let (two, system2) = make(Self.all("viewer").merging(["b.hwpx": "hop"]) { $1 })
            await two.take()
            system2.apps.remove("hop")
            #expect(two.former == "viewer")
            await two.giveBack()
            #expect(system2.now == Self.all("viewer").merging(["b.hwpx": "doocom"]) { $1 } && two.former == nil)
        }
    }

    @Test("macOS의 물음에서 거절하면 거기서 멈추고 오류로 말하지 않는다. 못 바꾼 것이 있으면 나머지를 하고 말한다")
    func refusals() async {
        await settled {
            let (own, system) = make(Self.all("viewer"))
            system.refuses = "a.hwpx"
            await own.take()
            #expect(system.asked == ["a.hwp", "b.hwp", "a.hwpx"] && own.trouble == nil && own.now == .mixed)
            #expect(own.former == "viewer", "이미 바뀐 둘은 되돌릴 수 있다")
            let (some, broken) = make(Self.all("viewer"))
            broken.fails = ["b.hwp"]
            await some.take()
            #expect(broken.asked.count == 4 && some.trouble == .some && some.now == .mixed && broken.now["b.hwp"] == "viewer")
            broken.fails = []
            await some.take()
            #expect(some.trouble == nil && some.now == .ours && some.former == "viewer")
            await some.giveBack()
            #expect(broken.now == Self.all("viewer"))
        }
        // 바뀌었는데 오류로 답해도 돌아갈 곳을 안다. 바꾸는 동안 앱이 앞으로 와도 실패한 것을 잊지 않는다.
        await settled {
            let (own, system) = make(Self.all("viewer"))
            (system.stumbles, system.during) = (["a.hwp"], { own.refresh() })
            #expect(!own.hasTaken)
            await own.take()
            #expect(own.now == .ours && own.trouble == .some && own.former == "viewer" && own.hasTaken)
            await own.giveBack()
            #expect(own.hasTaken, "되돌린 사람에게 다시 권하지 않는다")
        }
        let (own, system) = make(Self.all("viewer"))
        await settled(false) { await own.take() }
        #expect(own.trouble == .place && system.asked.isEmpty, "옮길 자리의 앱을 기본으로 삼지 않는다")
        let inner = NSError(domain: NSOSStatusErrorDomain, code: -128)
        #expect(Openers.isRefusal(NSError(domain: NSCocoaErrorDomain, code: 256, userInfo: [NSUnderlyingErrorKey: inner])) && !Openers.isRefusal(CocoaError(.featureUnsupported)))
    }

    private func buttons(_ view: NSView) -> [String] { view.descendants(NSButton.self).filter { !$0.isHiddenOrHasHiddenAncestor }.map(\.title) }

    @Test("설정은 지금 여는 앱과 할 수 있는 일만 보인다. 바꾸면 초점이 되돌리는 단추로 간다")
    func setting() async throws {
        try await settled {
            let (own, system) = make(Self.all("viewer"))
            let view = OpenerSetting(own)
            let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 512, height: 80), styleMask: [.titled], backing: .buffered, defer: true)
            window.contentView = view
            #expect(buttons(view) == ["두컴으로 열기"] && view.descendants(NSTextField.self).contains { $0.stringValue == "viewer" })
            window.makeFirstResponder(view.descendants(PushButton.self).first)
            await own.take()
            #expect(buttons(view) == ["viewer로 되돌리기"] && (window.firstResponder as? PushButton)?.title == "viewer로 되돌리기")
            system.apps.remove("viewer")
            view.renew()
            #expect(buttons(view).isEmpty && view.descendants(NSTextField.self).contains { !$0.isHidden && $0.stringValue.contains("모두 변경") })
        }
    }

    @Test("설정의 모습. 상태마다 넘치지 않는다")
    func settingLooks() async throws {
        let old = Openers.shared
        defer { Openers.shared = old }
        let states: [(String, [String: String], Bool)] = [("다른 앱", Self.all("Hancom Office HWP Viewer"), false), ("여러 개", Self.all("viewer").merging(["a.hwp": "hop"]) { $1 }, false), ("우리", Self.all("Hancom Office HWP Viewer"), true), ("우리-기록 없음", Self.all(Self.ours), false), ("옮길 자리", Self.all("viewer"), true), ("일부 실패", Self.all("viewer"), true)]
        for (name, now, takes) in states {
            let (own, system) = make(now)
            system.apps.insert("Hancom Office HWP Viewer")
            if name == "일부 실패" { system.fails = ["b.hwp"] }
            if takes { await settled(name != "옮길 자리") { await own.take() } }
            Openers.shared = own
            let view = SettingsView(preferences: Preferences(store: nil))
            view.select(1)
            for (looks, appearance) in Screen.appearances {
                let window = NSWindow(contentRect: view.frame, styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: true)
                (window.contentView, window.appearance) = (view, NSAppearance(named: appearance))
                view.layoutSubtreeIfNeeded()
                #expect(Screen.faults(in: view).isEmpty && view.frame.height == 690, "\(name): \(Screen.faults(in: view))")
                try Screen.shoot(view, "여는 앱-설정-\(name)-\(looks)")
            }
        }
    }

    @Test("첫 화면의 한 줄은 다른 앱이 열 때만 있고, 닫거나 바꾸면 사라져 다시 보이지 않는다")
    func offer() async throws {
        try await settled {
            for closes in [true, false] {
                let (own, _) = make(Self.all("Hancom Office HWP Viewer"))
                var done = 0
                let offer = OpenerOffer(own) { done += 1 }
                let view = StartView(recents: [], offer: offer)
                let window = NSWindow(contentRect: view.frame, styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: true)
                window.contentView = view
                for (looks, appearance) in Screen.appearances {
                    window.appearance = NSAppearance(named: appearance)
                    view.layoutSubtreeIfNeeded()
                    #expect(Screen.faults(in: view).isEmpty, "\(Screen.faults(in: view))")
                    try Screen.shoot(view, "여는 앱-첫 화면-\(looks)")
                }
                #expect(offer.descendants(NSTextField.self).first?.stringValue == "한글 문서가 Hancom Office HWP Viewer로 열립니다")
                let button = try #require(offer.descendants(ToolButton.self).first { $0.title == (closes ? "이 안내 닫기" : "두컴으로 열기") })
                window.makeFirstResponder(button)
                button.press()
                for _ in 0..<100 where done == 0 { try await Task.sleep(for: .milliseconds(10)) }
                #expect(done == 1 && offer.isHidden && window.firstResponder === view.start && (own.now == .ours) != closes)
            }
        }
    }
}
