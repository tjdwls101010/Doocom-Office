import AppKit
import DoocomKit
import UniformTypeIdentifiers

/// 문서에 든 그림을 파일로 꺼낸다. 넣은 때의 파일 그대로이고, Mac의 다른 앱이 열지 못하는 옛 그림(WMF, EMF)만 PNG로 바꾼다.
@MainActor
final class PictureExport: NSObject, NSOpenSavePanelDelegate {
    let album: PictureAlbum
    /// 폴더를 고르는 창에 적는 말
    let message: String

    init(album: PictureAlbum, warning: String? = nil) {
        self.album = album
        let (count, drawn) = (album.pictures.count, album.pictures.filter(\.drawn).count)
        let told = drawn == 0 ? "그림 \(count)개를 넣은 그대로 저장합니다." : drawn == count ? "옛 그림(WMF, EMF) \(count)개를 PNG로 바꿔 저장합니다." : "그림 \(count)개를 저장합니다. 옛 그림(WMF, EMF) \(drawn)개는 PNG로 바꿉니다."
        message = [warning, told + " 저장할 폴더를 선택하세요."].compactMap { $0 }.joined(separator: "\n")
    }

    // MARK: 여럿

    /// 여럿을 둘 폴더를 고르는 창
    var folderPanel: NSOpenPanel {
        let panel = NSOpenPanel()
        (panel.canChooseFiles, panel.canChooseDirectories, panel.canCreateDirectories) = (false, true, true)
        (panel.message, panel.prompt, panel.delegate) = (message, "저장", self)
        return panel
    }

    /// 창을 닫기 전에 잘못을 말한다.
    func panel(_ sender: Any, validate url: URL) throws {
        // 하나를 저장하는 창은 덮어쓸지를 시스템이 묻는다.
        if sender is NSOpenPanel { _ = try files(in: url) }
    }

    /// 만들 파일들. 있는 파일은 덮지 않는다.
    func files(in folder: URL) throws -> [URL] {
        let files = album.pictures.map { folder.appending(path: Self.onDisk($0.openableName)) }
        if let taken = files.first(where: { FileManager.default.fileExists(atPath: $0.path) }) {
            throw ImageExport.Problem("이 폴더에 “\(taken.lastPathComponent)” 파일이 이미 있습니다. 다른 폴더를 선택하거나 새 폴더를 만드세요.")
        }
        return files
    }

    /// 창에 보이는 이름의 `/`는 디스크 이름의 `:`이다. 그대로 두면 하위 폴더가 된다.
    nonisolated static func onDisk(_ name: String) -> String { name.replacing("/", with: ":") }

    /// PNG로 만들지 못해 원본으로 둔 그림의 수. 다른 스레드가 세고, 끝난 뒤에 읽는다.
    final class Tally: @unchecked Sendable {
        private let lock = NSLock()
        private var count = 0
        var kept: Int { lock.withLock { count } }
        func keep() { lock.withLock { count += 1 } }
    }

    /// 그림들을 만드는 일. 다른 스레드에서 돌린다. 그리지 못하는 옛 그림은 원본으로 둔다. 디스크가 막으면 거기서 멈추고 이미 만든 파일은 둔다.
    func work(to folder: URL, _ tally: Tally) throws -> @Sendable (_ goesOn: @escaping (Int, Int) -> Bool) throws -> Int {
        let (files, album) = (try files(in: folder), album)
        return { goesOn in
            for (index, file) in files.enumerated() {
                do { if try album.put(index, in: file.deletingLastPathComponent()) { tally.keep() } } catch { throw ExportJob.Interrupted(made: index, reason: error.localizedDescription) }
                if !goesOn(index + 1, files.count), index + 1 < files.count { throw ExportJob.Interrupted(made: index + 1, reason: nil) }
            }
            return files.count
        }
    }

    /// 다 만든 뒤에 덧붙일 말: 바꾼 것과 빠진 것
    func remark(_ tally: Tally) -> String {
        let drawn = album.pictures.filter(\.drawn).count - tally.kept
        return [
            drawn > 0 ? "옛 그림(WMF, EMF) \(drawn)개는 PNG로 바꿨습니다" : nil,
            tally.kept > 0 ? "옛 그림 \(tally.kept)개는 그리지 못해 원본으로 두었습니다" : nil,
            left,
        ].compactMap { $0 }.map { ". \($0)" }.joined()
    }

    /// 꺼내지 못한 것과 그 까닭
    var left: String? { album.skipped.first.map { "그림 \(album.skipped.count)개는 빠졌습니다(\(Wording.forPeople($0.reason)))" } }

    // MARK: 하나

    /// 옛 그림을 무엇으로 저장할지. 처음은 열리는 쪽이다.
    private(set) lazy var kind: NSPopUpButton = {
        let own = NSPopUpButton()
        own.addItems(withTitles: ["PNG", "원본(\((album.pictures.first?.format ?? "").uppercased()))"])
        own.setAccessibilityLabel("형식")
        (own.target, own.action) = (self, #selector(kindChosen))
        return own
    }()
    private weak var savePanel: NSSavePanel?

    /// 그림 하나를 저장할 창. 이름은 문서의 이름에서 온다.
    func savePanel(name: String, warning: String? = nil) -> NSSavePanel {
        let panel = NSSavePanel()
        panel.message = warning ?? ""
        panel.canCreateDirectories = true
        if album.pictures.first?.drawn == true {
            let options = NSStackView(views: [NSTextField(labelWithString: "형식"), kind])
            options.edgeInsets = NSEdgeInsets(top: 12, left: 20, bottom: 12, right: 20)
            options.setFrameSize(options.fittingSize)
            panel.accessoryView = options
        }
        savePanel = panel
        panel.nameFieldStringValue = named("\(name)-그림")
        kindChosen()
        return panel
    }

    var savesPNG: Bool { album.pictures.first?.drawn == true && kind.indexOfSelectedItem == 0 }

    /// 저장할 파일의 확장자
    var chosen: String { savesPNG ? "png" : album.pictures.first?.format ?? "png" }

    @objc private func kindChosen() {
        guard let panel = savePanel else { return }
        panel.allowedContentTypes = [UTType(filenameExtension: chosen)].compactMap { $0 }
        panel.nameFieldStringValue = named(panel.nameFieldStringValue)
    }

    /// 고른 형식의 확장자를 붙인 이름. 확장자를 빼면 시스템이 제 것을 붙여(`jpg` 대신 `jpeg`) 모두 저장한 것과 달라진다.
    func named(_ name: String) -> String {
        let own = name as NSString
        return (["png", album.pictures.first?.format].contains(own.pathExtension) ? own.deletingPathExtension : name) + ".\(chosen)"
    }
}

/// 본문에서 끌어낸 그림. 놓인 곳(Finder)이 자리를 알려 준 뒤에 파일을 만든다.
final class PicturePromise: NSObject, NSFilePromiseProviderDelegate {
    private let album: PictureAlbum
    private let index: Int
    private let name: String
    private let failed: @MainActor @Sendable (String) -> Void
    private static let queue: OperationQueue = {
        let own = OperationQueue()
        own.qualityOfService = .userInitiated
        return own
    }()

    private init(_ album: PictureAlbum, _ index: Int, _ name: String, _ failed: @escaping @MainActor @Sendable (String) -> Void) { (self.album, self.index, self.name, self.failed) = (album, index, name, failed) }

    /// 그림마다 하나. 하나뿐이면 번호가 없는 이름이다. 약속이 끝날 때까지 일할 것을 약속 자신이 붙들게 한다. 만들지 못한 까닭은 놓인 앱에만 가므로 `failed`로도 준다.
    static func providers(_ album: PictureAlbum, failed: @escaping @MainActor @Sendable (String) -> Void = { _ in }) -> [NSFilePromiseProvider] {
        album.pictures.indices.map { index in
            let type = UTType(filenameExtension: (album.pictures[index].openableName as NSString).pathExtension) ?? .data
            let picture = album.pictures[index].openableName
            let name = PictureExport.onDisk(album.pictures.count == 1 ? picture.replacing(#/ \d+(\.\w+)$/#) { String($0.1) } : picture)
            let own = PicturePromise(album, index, name, failed)
            let provider = NSFilePromiseProvider(fileType: type.identifier, delegate: own)
            provider.userInfo = own
            return provider
        }
    }

    func filePromiseProvider(_ filePromiseProvider: NSFilePromiseProvider, fileNameForType fileType: String) -> String { name }
    func operationQueue(for filePromiseProvider: NSFilePromiseProvider) -> OperationQueue { Self.queue }

    func filePromiseProvider(_ filePromiseProvider: NSFilePromiseProvider, writePromiseTo url: URL, completionHandler: @escaping ((any Error)?) -> Void) {
        do {
            try album.save(index, asPNG: album.pictures[index].drawn, to: url)
            completionHandler(nil)
        } catch {
            let (failed, reason) = (failed, error.localizedDescription)
            RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated { failed(reason) } }
            completionHandler(error)
        }
    }
}

extension DocumentWindowController {
    func pageView(_ view: PageView, picturesIn object: String) -> PictureAlbum? {
        guard let album = try? session.album(of: object, document: exportName), !album.pictures.isEmpty else { return nil }
        let drawn = album.pictures.first(where: \.drawn).map { "옛 그림(\($0.format.uppercased()))이라 PNG로 바꿔서 놓습니다" }
        let told = [drawn, PictureExport(album: album).left, pictureNote.isEmpty ? nil : "그림에는 암호가 걸리지 않습니다"].compactMap { $0 }
        if !told.isEmpty { say(told.joined(separator: ". ")) }
        return album
    }

    /// 고른 그림을 파일로. 묶음이라 여럿이면 폴더를 고른다.
    func savePicture() {
        guard let window, let object = session.context?.object?.object else { return }
        do {
            let export = PictureExport(album: try session.album(of: object, document: exportName), warning: lockWarning)
            guard export.album.pictures.count == 1 else { return saveAll(export) }
            let panel = export.savePanel(name: exportName, warning: lockWarning)
            panel.beginSheetModal(for: window) { [weak self] answer in
                guard answer == .OK, let url = panel.url, let self else { return }
                do {
                    try export.album.save(0, asPNG: export.savesPNG, to: url)
                    self.workspace.status.say("“\(url.lastPathComponent)”로 저장했습니다" + (export.left.map { ". \($0)" } ?? "") + self.pictureNote, act: ("Finder에서 보기", { FileLook.reveal([url]) }))
                } catch { self.say(error.localizedDescription, isUrgent: true) }
            }
        } catch { say(error.localizedDescription, isUrgent: true) }
    }

    /// 문서에 든 그림을 모두 폴더 하나에
    func saveAllPictures() {
        do {
            let album = try session.album(document: exportName)
            guard !album.pictures.isEmpty else {
                return say(album.skipped.isEmpty ? "이 문서에는 그림이 없습니다" : "꺼낼 수 있는 그림이 없습니다. " + (PictureExport(album: album).left ?? ""), isUrgent: true)
            }
            saveAll(PictureExport(album: album, warning: lockWarning))
        } catch { say(error.localizedDescription, isUrgent: true) }
    }

    private var pictureNote: String { session.summary?.protection == "password" ? ". 그림에는 암호가 걸리지 않습니다" : "" }

    private func saveAll(_ export: PictureExport) {
        guard let window else { return }
        let panel = export.folderPanel
        panel.beginSheetModal(for: window) { [weak self] answer in
            guard answer == .OK, let folder = panel.url, let self else { return }
            let tally = PictureExport.Tally()
            let note = self.pictureNote
            do { self.makeFiles(.pictures(note: { export.remark(tally) + note }), at: folder, try export.work(to: folder, tally)) } catch { self.say(error.localizedDescription, isUrgent: true) }
        }
    }
}
