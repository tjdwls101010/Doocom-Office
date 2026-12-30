import CDoocom
import CoreGraphics
import Foundation

/// 엔진에 등록된 명령 하나
public struct EngineCommand: Decodable, Sendable {
    public let id: String
    public let title: String
    public let description: String

    /// 이 앱에 들어 있는 엔진이 아는 모든 명령
    public static let registered: [EngineCommand] = JSONValue(parsing: takeString(doocom_commands()) ?? "").decoded([EngineCommand].self) ?? []
}

/// 커서가 있는 곳. 주소의 꼴은 CLI와 같다.
public struct Place: Decodable, Equatable, Sendable {
    public var section = 1
    public var line = 1
    public var column = 1
    /// 고른 글이나 칸들의 두 끝. 고른 것이 없으면 둘 다 커서다.
    public var from = "s1/p1@0"
    public var to = "s1/p1@0"
    /// 커서가 있는 자리. 거꾸로 골랐으면 `to`가 아니라 `from`이다.
    public var caret = "s1/p1@0"

    public init() {}
}

/// 쪽의 용지와 여백(포인트)
public struct Paper: Decodable, Equatable, Sendable {
    public let width, height, left, right, top, bottom, header, footer: Double
    /// 본문이 실제로 놓인 네모. 맞쪽 편집의 짝수 쪽과 제본 여백까지 셈한 것이다.
    public let body: Body
    /// 옆에 붙는 제본 여백
    public let gutter: Double
    /// 맞쪽 편집이라 왼쪽과 오른쪽 여백이 바뀐 쪽
    public let mirrored: Bool

    public struct Body: Decodable, Equatable, Sendable {
        public let x, y, width, height: Double
        public var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    }
}

/// 글자 사이의 한 자리와, 커서가 거기 서면 놓일 곳
public struct TextGap: Decodable, Equatable, Sendable {
    public let at: String
    private let page: Int
    private let x, y, height: Double
    public var place: PagePlace { PagePlace(page: page, rect: CGRect(x: x, y: y, width: 0, height: height)) }
}

/// 커서가 든 단이나 칸의 왼쪽 끝과 너비(포인트). 문단의 여백과 탭은 여기서 잰다.
public struct TextColumn: Decodable, Equatable, Sendable {
    public let left, width: Double
    public init(left: Double, width: Double) { (self.left, self.width) = (left, width) }
}

/// 고른 것이 무엇인가. 어떤 기능을 쓸 수 있는지가 여기서 정해진다.
public struct SelectionContext: Decodable, Equatable, Sendable {
    public struct Selected: Decodable, Equatable, Sendable {
        public enum Kind: String, Decodable, Sendable { case caret, text, cells, object }
        public let kind: Kind
        /// 셀 블록의 칸들. `r1c1:r2c3`
        public let cells: String?
    }

    public struct Object: Decodable, Equatable, Sendable {
        public let object: String
        /// `picture`, `text_box`, `rectangle`, `line`, `equation`, `embedded`…
        public let kind: String
    }

    public let selected: Selected
    /// 커서를 품은 가장 안쪽 표와, 그 표에서 커서가 있는 칸
    public let table: String?
    public let cell: String?
    /// 고른 개체나, 커서를 품은 글상자
    public let object: Object?
    public let cellName: CellName?

    public init() { (selected, table, cell, object, cellName) = (Selected(kind: .caret, cells: nil), nil, nil, nil, nil) }

    /// 표의 명령이 할 칸들
    public var cells: String? { selected.cells ?? cell }
    /// 개체를 통째로 골랐는가. 글상자 안에서 글을 치는 중이면 거짓이다.
    public var isObjectPicked: Bool { selected.kind == .object }
}

/// 여백에 번호를 적을 본문의 줄 하나. 자리는 쪽의 왼쪽 위에서 잰 포인트다.
public struct NumberedLine: Decodable, Equatable, Sendable {
    /// 쪽마다 1부터 센 번호. 단이 여럿이면 이어 센다.
    public let number: Int
    /// 줄이 든 단의 왼쪽 끝과, 거기서 앞 단이나 종이의 끝까지 빈 폭
    public let left, room: Double
    public let baseline: Double

    public init(number: Int, left: Double, room: Double, baseline: Double) { (self.number, self.left, self.room, self.baseline) = (number, left, room, baseline) }
}

/// 고치고 있는, 쪽마다 되풀이하는 글이 한 쪽에서 차지한 자리(포인트)
public struct RepeatedText: Decodable, Equatable, Sendable {
    public enum Kind: String, Decodable, Sendable { case header, footer, masterPage = "master_page" }
    public let kind: Kind
    /// 그 글의 첫 문단. 같은 갈래의 다른 글과 가른다.
    public let at: String
    /// 커서가 보이는 쪽인가
    public let hasCaret: Bool
    public let x, y, width, height: Double
    public var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}

/// 한 쪽에 쓰이거나 그 쪽의 문단에 달린 머리말이나 꼬리말
public struct RunningText: Decodable, Equatable, Sendable {
    /// 이 쪽에 실제로 보이는가. 감추었거나 다른 쪽의 것이면 문단에 달려 있어도 보이지 않는다.
    public let shown: Bool
    public let kind: RepeatedText.Kind
    /// 놓일 쪽: `every`, `odd`, `even`
    public let pages: String
    /// 그 개체의 주소. 앞쪽의 문단에 달려 있을 수 있다.
    public let object: String
    /// 여기서부터 쓰인다(1부터 센 쪽).
    public let fromPage: Int
    /// 글만 바꿔도 잃는 것이 없을 때만 있다. 번호는 `{page}`와 `{pages}`다.
    public let text: String?
    public let alignment: String?
}

/// 고른 곳의 모양
public struct SelectedFormats: Equatable, Sendable {
    /// 열쇠는 `char.format`과 `para.format`의 `set` 안의 이름이다.
    public var char: Properties
    public var para: Properties
    /// 섞였으면 `nil`이다.
    public var style: String?
    /// `none`, `bullet`, `number`, `outline`. 섞였으면 `nil`이다.
    public var list: String?
}

public struct OutlineEntry: Decodable, Equatable, Sendable {
    public let at: String
    /// 1부터
    public let level: Int
    /// 저절로 매겨진 번호
    public let label: String?
    public let text: String
    public let page: Int?
}

public struct StyleInfo: Decodable, Equatable, Sendable {
    public let name: String
    /// `paragraph`나 `character`
    public let kind: String
    public let font: String?
    /// `10pt`
    public let size: String
    public let bold: Bool
    public let color: String
}

/// 이 Mac에 없어 다른 것으로 그리는 글꼴
public struct MissingFont: Decodable, Equatable, Sendable {
    /// 문서에 적힌 이름
    public let font: String
    /// 대신 그리는 글꼴의 PostScript 이름. 그릴 것이 없으면 `nil`이다.
    public let drawnWith: String?
    /// 그 글꼴로 쓴 첫 글
    public let from, to: String
}

/// 글자를 그리는 글꼴
public struct DrawnFont: Decodable, Equatable, Sendable {
    /// PostScript 이름
    public let name: String
    /// 이미 굵은 글꼴이라 획을 덧그리지 않는다.
    public let heavy: Bool
}

/// 찾은 곳 하나
public struct Match: Decodable, Equatable, Sendable {
    public let from: String
    public let to: String
    public let text: String
    public let page: Int?
    public let before: String
    public let after: String
    /// 표의 칸이면 그 자리와 이름
    public let cell: CellName?
}

/// 표의 칸 하나의 자리(1부터)와, 첫 열과 첫 행에 적힌 이름
public struct CellName: Decodable, Equatable, Sendable {
    public let row, column: Int
    public let rowName, columnName: String?

    /// "3행 4열, 개발, 기한"
    public var spoken: String { ["\(row)행 \(column)열", rowName, columnName].compactMap { $0 }.joined(separator: ", ") }

    /// "개발 · 기한". 이름이 없는 쪽은 "3행"이나 "4열"이다.
    public var short: String { "\(rowName ?? "\(row)행") · \(columnName ?? "\(column)열")" }
}

/// 찾은 것들. 모두 자세히 적지는 않는다.
public struct Matches: Decodable, Equatable, Sendable {
    public var total = 0
    /// 지금 고른 글이 찾은 것 가운데 몇 번째인가. 0부터 센다.
    public var here: Int?
    public var found: [Match] = []

    public init() {}
}

/// 문단 하나의 글과 주소. 컨트롤은 U+FFFC 한 글자라 자리가 어긋나지 않는다.
public struct TextParagraph: Decodable, Equatable, Sendable {
    public let at: String
    public let page: Int?
    public let text: String
}

/// 문서의 필드 하나: 누름틀, 하이퍼링크, 책갈피, 이름이 있는 칸, 그 밖의 필드
public struct FieldEntry: Decodable, Equatable, Sendable {
    /// `click_here`, `hyperlink`, `bookmark`, `cell`, …
    public let kind: String
    public let name: String
    /// 시작하는 자리
    public let at: String
    /// 지금 값. 채우지 않은 누름틀과 개체에 건 링크는 빈 글이다.
    public let text: String
    /// 하이퍼링크가 가리키는 것의 갈래(`web`, `mail`, `bookmark`, `file`)와 주소. 문서에 적힌 그대로라 믿을 수 없다.
    public let link: String?
    public let target: String?
}

/// 쪽 하나의 조판 부호와 보이지 않는 선(포인트)
public struct PageMarks: Decodable, Equatable, Sendable {
    public struct Sign: Decodable, Equatable, Sendable {
        public enum Kind: String, Decodable, Sendable { case space, tab, lineBreak = "line_break", paragraphEnd = "paragraph_end" }
        public let sign: Kind
        public let x, y, width, height: Double
    }

    /// 보이지 않는 설정이 놓인 자리와 그 이름
    public struct Tag: Decodable, Equatable, Sendable {
        public let text: String
        public let x, y: Double
    }

    /// 테두리가 없는 변
    public struct Line: Decodable, Equatable, Sendable { public let x1, y1, x2, y2: Double }

    public var signs: [Sign] = []
    public var tags: [Tag] = []
    public var lines: [Line] = []
    public init() {}
}

/// 쪽 위의 한 점 아래에 있는 것
public struct Under: Decodable, Equatable, Sendable {
    /// 그 점이 놓인 글자의 앞(`s1/p3@5`). 개체 위면 없다.
    public let at: String?
    /// 거기 걸린 하이퍼링크
    public let link: FieldEntry?
}

/// 쪽 위에서 끌어 바꿀 수 있는 것들(포인트)
public struct PageGeometry: Decodable, Equatable, Sendable {
    /// 경계선 하나. 번호는 `table.move_border`의 `border`이고, 0번은 표의 왼쪽이나 위쪽 끝이다.
    public struct Border: Equatable, Sendable {
        public let number: Int
        public let at: Double
    }

    public struct Table: Decodable, Equatable, Sendable {
        public let table: String
        public let columns: [Border]
        public let rows: [Border]
    }

    public struct Object: Decodable, Equatable, Sendable {
        public let object: String
        public let kind: String
        /// 글 뒤에 깔렸다.
        public let isBehind: Bool
        public let x, y, width, height: Double
        private enum CodingKeys: String, CodingKey { case object, kind, x, y, width, height, isBehind = "behind" }
        public var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    }

    /// 표 안과 표에 가까운 줄에서 글이 덮는 네모. 글이 없는 줄은 너비가 0이다.
    public struct Text: Decodable, Equatable, Sendable {
        public let x, y, width, height: Double
        public var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    }

    public var tables: [Table] = []
    public var objects: [Object] = []
    /// 표가 있는 쪽에만 있다.
    public var text: [Text] = []

    public init() {}
}

extension PageGeometry.Border: Decodable {
    /// 엔진은 `[번호, 자리]`의 짝으로 준다.
    public init(from decoder: Decoder) throws {
        var pair = try decoder.unkeyedContainer()
        (number, at) = (try pair.decode(Int.self), try pair.decode(Double.self))
    }
}

/// 문서의 값싼 요약
public struct Summary: Decodable, Equatable, Sendable {
    public let format: String
    public let protection: String?
    public let objects: [String: Int]
}

public struct Statistics: Decodable, Equatable, Sendable {
    public let characters, charactersWithoutSpaces, words, everyParagraph, sections, pages: Int
}

/// 고른 글의 글자 수. 문서 정보와 같은 셈이다.
public struct SelectionCount: Decodable, Equatable, Sendable {
    public let characters, charactersWithoutSpaces: Int
}

/// 클립보드에 올릴 것. `native`는 이 앱이 떠 있는 동안 모양까지 옮기는 이름표다.
public struct ClipboardContent: Decodable, Sendable {
    public let native: String
    public let html: String
    public let text: String
}

/// 작업 기록의 한 줄. 같은 문단에서 이어 쓰고 지운 것은 엔진이 한 줄로 묶는다.
public struct HistoryStep: Decodable, Equatable, Sendable {
    public enum Kind: String, Decodable, Sendable {
        case opened
        /// 오래된 것을 버려, 남은 것 가운데 가장 오래된 문서다.
        case oldest, done
    }

    public let id: UInt64
    public let name: String
    public let kind: Kind
    /// 되돌려서 지금 문서에는 없다.
    public let isUndone, isNow: Bool
    /// 두컴 AI가 한 일이면 그 요청이 고친 곳의 수
    public let taken: Int?
    private let atMillis: UInt64
    private let savedMillis: UInt64?
    public var at: Date { Date(timeIntervalSince1970: Double(atMillis) / 1000) }
    /// 이 줄까지 한 채로 마지막으로 저장한 때
    public var saved: Date? { savedMillis.map { Date(timeIntervalSince1970: Double($0) / 1000) } }

    private enum CodingKeys: String, CodingKey { case id, name, kind, isUndone, isNow, taken, atMillis = "at", savedMillis = "saved" }
}

/// 되돌린 채로 새 일을 해서 버린 작업들
public struct DroppedWork: Decodable, Equatable, Sendable {
    public let id: UInt64
    public let count: Int
    /// 작업 기록에서 돌아간 뒤에 버렸는가. 아니면 ⌘Z로 돌아간 것이다.
    public let byTravel: Bool
    private let atMillis: UInt64
    public var at: Date { Date(timeIntervalSince1970: Double(atMillis) / 1000) }

    private enum CodingKeys: String, CodingKey { case id, count, byTravel, atMillis = "at" }
}

/// 목록에서 지난 때로 가 있는 동안 그 뒤에 있는 줄의 수. ⌘Z로 돌아간 것이면 0이다.
public struct LeftBehind: Decodable, Equatable, Sendable {
    /// 파일에도 없어, 지금 닫으면 사라질 것
    public let lost: Int
    /// 저장한 파일에는 있는 것. 지금 문서를 저장하면 파일에서도 사라진다.
    public let inFile: Int
    public var isEmpty: Bool { lost + inFile == 0 }
    public init(lost: Int = 0, inFile: Int = 0) { (self.lost, self.inFile) = (lost, inFile) }
}

public struct HistoryList: Decodable, Equatable, Sendable {
    public let steps: [HistoryStep]
    public let dropped: [DroppedWork]
    public let leftBehind: LeftBehind
    public init(steps: [HistoryStep], dropped: [DroppedWork], leftBehind: LeftBehind = LeftBehind()) { (self.steps, self.dropped, self.leftBehind) = (steps, dropped, leftBehind) }
}

/// 작업 기록의 한 줄에서 한 일
public struct HistoryDetail: Decodable, Equatable, Sendable {
    /// 무엇이 바뀌었는가. `text`가 새로 쓴 글인지 그저 그 자리의 글인지 이것으로 안다.
    public enum Kind: String, Decodable, Sendable { case text, look, object, setting }

    public let page: Int?
    public let kind: Kind
    /// 지금 것. 지우기만 했으면 비고, 모양만 바꿨으면 그 문단의 처음이고, 개체면 넣은 것의 갈래(`table`, `picture`…)다.
    public let text: String
    /// 옛것. 더하기만 했거나 모양만 바꿨으면 비었고, 개체면 지운 것의 갈래다.
    public let was: String
}
