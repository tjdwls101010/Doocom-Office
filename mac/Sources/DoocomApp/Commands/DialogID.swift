/// 대화상자의 이름. 내용은 `Dialogs/`에 있다.
enum DialogID: String, CaseIterable, Sendable {
    case charShape, paraShape, tabs, paraBorder, styles, numbering
    case createTable, table, cellBorder, splitCell, insertLines, deleteLines
    case insertPicture, object
    case pageSetup, section, columns, headerFooter, pageNumber, hide, noteShape
    case replace, goTo, characters, clickHere, bookmark, hyperlink, editClickHere, editBookmark, editHyperlink
    case pasteSpecial, password, information
}
