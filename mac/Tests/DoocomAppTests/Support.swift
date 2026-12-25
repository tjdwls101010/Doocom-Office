import AppKit

/// 시험이 쓰고 버릴 폴더. 샌드박스 안에서 도는 시험은 TMPDIR이 가리키는 곳에만 쓸 수 있는데, `FileManager.temporaryDirectory`는 그것을 보지 않는다.
func temporaryFolder() throws -> URL {
    let base = ProcessInfo.processInfo.environment["TMPDIR"].map { URL(filePath: $0) } ?? FileManager.default.temporaryDirectory
    let folder = base.appending(path: UUID().uuidString)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
}

func fixture(_ name: String) -> URL { URL(filePath: #filePath).appending(path: "../../../../tests/fixtures/\(name)").standardized }

/// 단추를 누른다. `performClick`은 눌린 모습을 보이느라 실행 고리를 돌리고 멈추게 하는데, 그 멈춤이 늦으면 시험을 돌리는 바깥 고리를 멈춘다. 그러면 남은 시험을 돌리지 않고도 성공으로 끝난다.
extension NSButton {
    func press() {
        guard isEnabled else { return }
        if let cell = cell as? NSButtonCell, !cell.showsStateBy.isEmpty { setNextState() }
        sendAction(action, to: target)
    }
}

extension NSView {
    func descendants<V: NSView>(_ type: V.Type) -> [V] { subviews.flatMap { (($0 as? V).map { [$0] } ?? []) + $0.descendants(type) } }
    func descendant<V: NSView>(_ type: V.Type) -> V? { descendants(type).first }
}
