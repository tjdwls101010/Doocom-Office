import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

extension Command {
    static func sample(_ id: CommandID, keys: [DefaultShortcut]) -> Command { Command(id, id.name, "", [], .at(.file, 0), .screen(.about), keys: keys) }
}

/// 명령 표에서 빠진 것이 없는가
@MainActor
struct CommandTableTests {
    /// 메뉴 막대에 있는 모든 항목
    private func items(_ menu: NSMenu) -> [NSMenuItem] { menu.items.flatMap { [$0] + ($0.submenu.map(items) ?? []) } }

    @Test("모든 명령이 메뉴 막대에 있다")
    func everyCommandIsInTheMenu() {
        let bar = MainMenu.make(appName: "시험", keymap: Keymap())
        let inMenu = Set(items(bar).compactMap { ($0.representedObject as? MenuCommand)?.id })
        let missing = CommandTable.all.map(\.id).filter { !inMenu.contains($0) }
        #expect(missing.isEmpty, "메뉴에 없는 명령: \(missing)")
    }

    @Test("메뉴의 차례는 한컴을 따른다")
    func menuOrder() {
        let bar = MainMenu.make(appName: "시험", keymap: Keymap())
        #expect(bar.items.map(\.title) == ["시험", "파일", "편집", "보기", "입력", "서식", "쪽", "표", "도구", "윈도우", "도움말"])
    }

    @Test("엔진에 등록된 명령은 모두 화면에서 닿는다")
    func everyEngineCommandIsReachable() {
        let known = Set(EngineName.allCases.map(\.rawValue))
        let unreachable = EngineCommand.registered.map(\.id).filter { !known.contains($0) }
        #expect(!EngineCommand.registered.isEmpty)
        #expect(unreachable.isEmpty, "화면에 없는 엔진 명령: \(unreachable). EngineName과 명령 표에 더한다")
    }

    @Test("명령의 이름과 그림이 모두 있다")
    func namesAndIcons() {
        #expect(Set(CommandTable.all.map(\.id)).count == CommandTable.all.count)
        for command in CommandTable.all {
            #expect(!command.title.isEmpty && !command.english.isEmpty, "\(command.id)")
            #expect(command.icon?.exists ?? true, "\(command.id)의 그림이 없다")
        }
    }

    @Test("리본에 적힌 명령은 모두 명령 표에 있다")
    func ribbonCommandsExist() {
        let missing = RibbonLayout.tabs.flatMap(\.groups).flatMap(\.commands).filter { CommandTable.find($0) == nil }
        #expect(missing.isEmpty, "\(missing)")
        // 이름만 있는 단추는 옆의 것과 글이 나란하지 않아 빈자리처럼 보인다.
        let bare = RibbonLayout.tabs.flatMap(\.groups).flatMap(\.commands).filter { CommandTable.find($0)?.icon == nil && $0 != "edit.paste.text" }
        #expect(bare.isEmpty, "그림이 없는 리본 단추: \(bare)")
    }

    @Test("엔진에 없는 기능은 꺼지고 이유를 말한다")
    func missingEngineCommand() {
        var state = DocumentState()
        #expect(CommandTable["char.bold"].unavailable(in: state) == "아직 준비 중인 기능입니다")
        state.engineCommands = [.charShape, .cellMerge]
        #expect(CommandTable["char.bold"].unavailable(in: state) == nil)
        #expect(CommandTable["cell.merge"].unavailable(in: state) == "셀 블록을 잡은 뒤에 쓸 수 있습니다(F5)")
        state.context.cells = [2, 3]
        #expect(CommandTable["cell.merge"].unavailable(in: state) == nil)
    }

    @Test("켜고 끄는 명령은 지금 값의 반대를 보내고, 섞였으면 켠다")
    func toggling() throws {
        func bold(_ value: JSONValue) -> [String: JSONValue] {
            var state = DocumentState()
            state.char = Properties(["bold": value])
            (state.place.from, state.place.to) = ("s1/p1@0", "s1/p1@4")
            guard case .engine(let call) = CommandTable["char.bold"].action else { return [:] }
            return call.arguments(state)
        }
        #expect(bold(true) == ["bold": false, "from": "s1/p1@0", "to": "s1/p1@4"])
        #expect(bold(false)["bold"] == true)
        #expect(bold(.null)["bold"] == true)
        #expect(CommandTable["char.bold"].check?(DocumentState()) == .off)
    }
}
