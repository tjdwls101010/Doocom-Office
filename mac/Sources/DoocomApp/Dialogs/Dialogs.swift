import DoocomKit

/// 대화상자의 내용은 하는 일이 가까운 것끼리 파일을 나눠 이 아래에 더한다.
@MainActor
enum Dialogs {
    static func spec(_ id: DialogID, _ state: DocumentState) -> DialogSpec {
        switch id {
        case .charShape: charShape
        case .paraShape: paraShape
        case .tabs: tabs
        case .paraBorder: paraBorder
        case .styles: styles(state)
        case .numbering: numbering
        case .createTable: createTable
        case .table: table
        case .cellBorder: cellBorder
        case .splitCell: splitCell
        case .insertPicture: insertPicture
        case .object: object(state)
        case .pageSetup: pageSetup
        case .section: section
        case .columns: columns
        case .headerFooter: headerFooter
        case .pageNumber: pageNumber
        case .noteShape: noteShape
        case .replace: replace
        case .goTo: goTo(state)
        case .characters: characters
        case .clickHere: clickHere
        case .bookmark: bookmark
        case .hyperlink: hyperlink
        case .password: password
        case .information: information
        }
    }

    /// 여러 대화상자가 함께 쓰는 선의 종류
    static let lineKinds = [("solid", "실선"), ("dash", "파선"), ("dot", "점선"), ("dash-dot", "일점쇄선"), ("dash-dot-dot", "이점쇄선"), ("double", "두 줄"), ("thin-thick", "가는 줄·굵은 줄"), ("thick-thin", "굵은 줄·가는 줄"), ("wave", "물결")]
    static let numberFormats = [("1", "1, 2, 3"), ("①", "①, ②, ③"), ("I", "I, II, III"), ("i", "i, ii, iii"), ("A", "A, B, C"), ("a", "a, b, c"), ("가", "가, 나, 다"), ("ㄱ", "ㄱ, ㄴ, ㄷ"), ("일", "일, 이, 삼"), ("一", "一, 二, 三")]
}
