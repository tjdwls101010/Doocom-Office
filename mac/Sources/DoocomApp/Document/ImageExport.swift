import AppKit
import DoocomKit

/// 쪽들을 PNG 파일로 내보낸다. PDF로 내보낸 것과 같은 쪽이다. 폴더를 고르는 창에 쪽 범위와 해상도를 묻는 칸을 붙인다.
@MainActor
final class ImageExport: NSObject, NSOpenSavePanelDelegate {
    struct Problem: LocalizedError {
        let errorDescription: String?
        init(_ reason: String) { errorDescription = reason }
    }

    static let resolutions = [96, 150, 300, 600]

    private let pages: PrintedPages
    /// 파일 이름의 앞부분
    private let name: String
    let range = NSTextField(string: "")
    let resolution = NSPopUpButton()

    /// 폴더를 고르는 창에 적는 말. `warning`이 있으면 앞에 온다.
    let message: String

    init(session: EngineSession, name: String, warning: String? = nil) {
        // 창에 보이는 이름의 `/`는 디스크 이름의 `:`이다. 그대로 두면 하위 폴더가 된다.
        (pages, self.name) = (session.printed(), name.replacing("/", with: ":"))
        message = [warning, "쪽마다 PNG 파일을 하나씩 생성합니다. 저장할 폴더를 선택하세요."].compactMap { $0 }.joined(separator: "\n")
        super.init()
        range.placeholderString = "모두 (예: 1-3, 7)"
        range.setAccessibilityLabel("내보낼 쪽")
        range.widthAnchor.constraint(equalToConstant: 160).isActive = true
        for dpi in Self.resolutions {
            resolution.addItem(withTitle: "\(dpi) dpi")
            resolution.lastItem?.tag = dpi
        }
        resolution.selectItem(withTag: 150)
        resolution.setAccessibilityLabel("해상도")
    }

    var panel: NSOpenPanel {
        let panel = NSOpenPanel()
        (panel.canChooseFiles, panel.canChooseDirectories, panel.canCreateDirectories) = (false, true, true)
        panel.message = message
        panel.prompt = "내보내기"
        panel.accessoryView = options
        panel.isAccessoryViewDisclosed = true
        panel.delegate = self
        return panel
    }

    /// 창에 붙이는 칸들
    private(set) lazy var options: NSView = {
        let options = NSStackView(views: [NSTextField(labelWithString: "쪽"), range, NSTextField(labelWithString: "해상도"), resolution])
        options.edgeInsets = NSEdgeInsets(top: 12, left: 20, bottom: 12, right: 20)
        options.setFrameSize(options.fittingSize)
        return options
    }()

    /// 창을 닫기 전에 잘못을 말한다.
    func panel(_ sender: Any, validate url: URL) throws { _ = try files(in: url) }

    /// 0부터 센 쪽과 그 쪽을 담을 파일들. 있는 파일은 덮지 않는다.
    func files(in folder: URL) throws -> [(page: Int, file: URL)] {
        let files = try Self.pages(range.stringValue, count: pages.count).map { page in
            (page - 1, folder.appending(path: "\(name)-\(String(format: "%03d", page)).png"))
        }
        if let taken = files.first(where: { FileManager.default.fileExists(atPath: $0.1.path) }) {
            throw Problem("이 폴더에 “\(taken.1.lastPathComponent)” 파일이 이미 있습니다. 다른 폴더를 선택하거나 새 폴더를 만드세요.")
        }
        return files
    }

    /// 고른 쪽들을 만드는 일. 다른 스레드에서 돌린다. 중간에 멈추거나 실패하면 이미 만든 파일은 둔다.
    func work(to folder: URL) throws -> @Sendable (_ goesOn: @escaping (Int, Int) -> Bool) throws -> Int {
        let (files, pages, dpi) = (try files(in: folder), pages, Double(resolution.selectedTag()))
        return { goesOn in
            for (index, own) in files.enumerated() {
                do { try pages.exportPNG(page: own.page, dpi: dpi, to: own.file) } catch { throw ExportJob.Interrupted(made: index, reason: error.localizedDescription) }
                if !goesOn(index + 1, files.count), index + 1 < files.count { throw ExportJob.Interrupted(made: index + 1, reason: nil) }
            }
            return files.count
        }
    }

    /// `1-3, 7`을 쪽 번호들로. 비어 있으면 모든 쪽이다.
    static func pages(_ text: String, count: Int) throws -> [Int] {
        let parts = text.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        if parts.isEmpty { return Array(1...max(1, count)) }
        var pages = Set<Int>()
        for part in parts {
            let ends = part.split(whereSeparator: { "-–~".contains($0) }).map { Int($0.trimmingCharacters(in: .whitespaces)) }
            guard (1...2).contains(ends.count), let first = ends[0], let last = ends[ends.count - 1], first <= last else { throw Problem("“\(part)”은 쪽 범위가 아닙니다. 1-3, 7과 같이 입력하세요.") }
            guard first >= 1, last <= count else { throw Problem("이 문서는 \(count)쪽까지입니다.") }
            pages.formUnion(first...last)
        }
        return pages.sorted()
    }
}
