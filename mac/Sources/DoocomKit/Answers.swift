import CDoocom
import CoreGraphics
import Foundation

/// 엔진에 등록된 명령 하나
public struct EngineCommand: Decodable, Sendable {
    public let id: String
    public let title: String
    public let description: String
    public let example: String

    /// 이 앱에 들어 있는 엔진이 아는 모든 명령
    public static let registered: [EngineCommand] = JSONValue(parsing: takeString(doocom_commands()) ?? "").decoded([EngineCommand].self) ?? []
}

/// 커서가 있는 곳. 주소의 꼴은 CLI와 같다.
public struct Place: Decodable, Equatable, Sendable {
    public var section: Int
    public var line: Int
    public var column: Int
    public var from: String
    public var to: String

    public init(section: Int, line: Int, column: Int, from: String, to: String) {
        (self.section, self.line, self.column, self.from, self.to) = (section, line, column, from, to)
    }
}

/// 쪽의 용지와 여백(포인트)
public struct Paper: Decodable, Equatable, Sendable {
    public let width, height, left, right, top, bottom, header, footer: Double

    public init(width: Double, height: Double, left: Double, right: Double, top: Double, bottom: Double, header: Double, footer: Double) {
        (self.width, self.height, self.left, self.right) = (width, height, left, right)
        (self.top, self.bottom, self.header, self.footer) = (top, bottom, header, footer)
    }
}

/// 고른 것이 무엇인가. 어떤 기능을 쓸 수 있는지가 여기서 정해진다.
public struct SelectionContext: Decodable, Equatable, Sendable {
    public struct Object: Decodable, Equatable, Sendable {
        public let at: String
        /// `picture`, `shape`, `textbox`, `equation`, `chart`
        public let kind: String

        public init(at: String, kind: String) { (self.at, self.kind) = (at, kind) }
    }

    /// 커서를 품은 가장 안쪽 표의 주소
    public var table: String?
    /// 셀 블록이면 고른 줄과 칸의 수
    public var cells: [Int]?
    public var object: Object?

    public init(table: String? = nil, cells: [Int]? = nil, object: Object? = nil) { (self.table, self.cells, self.object) = (table, cells, object) }
}

public struct OutlineEntry: Decodable, Equatable, Sendable {
    public let at: String
    /// 1부터
    public let level: Int
    public let text: String
    public let page: Int

    public init(at: String, level: Int, text: String, page: Int) { (self.at, self.level, self.text, self.page) = (at, level, text, page) }
}

public struct StyleInfo: Decodable, Equatable, Sendable {
    public let name: String
    /// `paragraph`나 `character`
    public let kind: String
    public let font: String
    public let sizePt: Double
    public let bold: Bool
    public let color: String

    public init(name: String, kind: String = "paragraph", font: String, sizePt: Double, bold: Bool = false, color: String = "#000000") {
        (self.name, self.kind, self.font, self.sizePt, self.bold, self.color) = (name, kind, font, sizePt, bold, color)
    }
}

/// 찾은 곳 하나
public struct Match: Decodable, Equatable, Sendable {
    public let from: String
    public let to: String
    public let page: Int?
    public let before: String
    public let match: String
    public let after: String

    public init(from: String, to: String, page: Int?, before: String, match: String, after: String) {
        (self.from, self.to, self.page, self.before, self.match, self.after) = (from, to, page, before, match, after)
    }
}

/// 문단 하나의 글과 주소. 컨트롤은 U+FFFC 한 글자라 자리가 어긋나지 않는다.
public struct TextParagraph: Decodable, Equatable, Sendable {
    public let at: String
    public let page: Int?
    public let text: String
    public let editable: Bool
}

/// 쪽 위에서 끌어 바꿀 수 있는 것들(포인트)
public struct PageGeometry: Decodable, Equatable, Sendable {
    public struct Table: Decodable, Equatable, Sendable {
        public let at: String
        /// 이 쪽에 보이는 칸 경계의 x와 줄 경계의 y. 처음과 끝은 표의 바깥 선이다.
        public let columns: [Double]
        public let rows: [Double]

        public init(at: String, columns: [Double], rows: [Double]) { (self.at, self.columns, self.rows) = (at, columns, rows) }
    }

    public struct Object: Decodable, Equatable, Sendable {
        public let at: String
        public let kind: String
        public let x, y, width, height: Double

        public init(at: String, kind: String, x: Double, y: Double, width: Double, height: Double) {
            (self.at, self.kind, self.x, self.y, self.width, self.height) = (at, kind, x, y, width, height)
        }

        public var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    }

    public var tables: [Table]
    public var objects: [Object]

    public init(tables: [Table] = [], objects: [Object] = []) { (self.tables, self.objects) = (tables, objects) }
}

/// 문서의 값싼 요약
public struct Summary: Decodable, Equatable, Sendable {
    public let format: String
    public let protection: String?
    public let pages, sections, paragraphs, characters: Int
    public let objects: [String: Int]
    public let warnings: [String]
}

/// 클립보드에 올릴 것. `native`는 우리끼리 모양까지 옮기는 형식(base64)이다.
public struct ClipboardContent: Decodable, Sendable {
    public let native: String
    public let html: String
    public let text: String
}
