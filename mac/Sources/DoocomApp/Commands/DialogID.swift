/// 대화상자의 이름. 내용은 `Dialogs/`에 있다.
enum DialogID: String, CaseIterable, Sendable {
    case charShape, paraShape, tabs, paraBorder, styles, numbering
    case createTable, table, cellBorder, splitCell
    case insertPicture, object
    case pageSetup, section, columns, headerFooter, pageNumber, noteShape
    case replace, goTo, characters, clickHere, bookmark, hyperlink
    case password, information
}
