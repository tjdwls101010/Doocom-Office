import DoocomKit

/// 화면이 부르는 엔진 명령. 이름과 인자의 정본은 엔진의 등록소(`doocom commands`)다.
enum EngineName: String, CaseIterable, Sendable {
    case textInsert = "text.insert", textDelete = "text.delete", textPaste = "text.paste", textReplace = "text.replace"
    case charFormat = "char.format", charAdjust = "char.adjust"
    case paraFormat = "para.format", paraAdjust = "para.adjust", paraTighten = "para.tighten"
    case styleApply = "style.apply", styleCreate = "style.create", styleEdit = "style.edit", styleDelete = "style.delete"
    case listBullet = "list.bullet", listNumber = "list.number", listOutline = "list.outline", listRemove = "list.remove", listLevel = "list.level"
    case tableCreate = "table.create", tableFormat = "table.format", tableResize = "table.resize"
    case tableInsertRows = "table.insert_rows", tableInsertColumns = "table.insert_columns", tableDeleteRows = "table.delete_rows", tableDeleteColumns = "table.delete_columns"
    case tableResizeRows = "table.resize_rows", tableResizeColumns = "table.resize_columns", tableMoveBorder = "table.move_border"
    case tableEqualizeRows = "table.equalize_rows", tableEqualizeColumns = "table.equalize_columns", tableSum = "table.sum", tableToText = "table.to_text", tableFromText = "table.from_text"
    case cellMerge = "cell.merge", cellSplit = "cell.split", cellFormat = "cell.format", cellBorder = "cell.border"
    case objectFormat = "object.format", objectResize = "object.resize", objectTurn = "object.turn", objectOrder = "object.order", objectMove = "object.move", objectCaption = "object.caption", objectDelete = "object.delete"
    case pictureInsert = "picture.insert", pictureFormat = "picture.format", pictureCrop = "picture.crop"
    case shapeInsert = "shape.insert", shapeFormat = "shape.format"
    case pageSetup = "page.setup", pageBreak = "page.break", pageHeader = "page.header", pageFooter = "page.footer", pageNumber = "page.number", pageHide = "page.hide"
    case numberRestart = "number.restart", sectionSplit = "section.split", sectionFormat = "section.format", columnFormat = "column.format", columnBreak = "column.break"
    case noteInsert = "note.insert", noteFormat = "note.format"
    case information = "document.information"
    case fieldClickHere = "field.click_here", fieldBookmark = "field.bookmark", fieldHyperlink = "field.hyperlink"
    case fieldFill = "field.fill", fieldFormat = "field.format", fieldRemove = "field.remove"

    /// 화면이 다른 길로 하는 일이라 부르지 않는 명령과, 그 길
    static let elsewhere: [String: String] = [
        "cell.clear": "셀 블록에서 지우기 키가 비운다", "format.copy": "모양 복사는 다른 문서로도 옮기려고 값을 집어 `char.format`과 `para.format`으로 입힌다",
        // 사람은 글을 고르고 치거나 끌어다 놓는다. 주소로 부르는 쪽(두컴 AI와 스크립트)은 그럴 수 없어 문단을 통째로 다루는 명령이 따로 있다.
        "text.rewrite": "문단의 글을 고쳐 친다", "para.delete": "문단을 고르고 지운다", "para.move": "고른 글을 끌거나 오려 붙인다", "table.copy_look": "모양 복사로 칸의 모양을 옮긴다",
        "format.match": "서식 맞추기 창이 고른 곳들로 부른다", "document.start": "첫 화면의 갤러리가 템플릿을 새 창으로 연다",
    ]

    /// 명령이 어디에 하는 일인가. 인자의 이름은 엔진이 정했다.
    private enum Target { case range, caret, table, cells, object, field, document }

    private var target: Target {
        switch self {
        case .charFormat, .charAdjust, .paraFormat, .paraAdjust, .paraTighten, .styleApply, .listBullet, .listNumber, .listOutline, .listRemove, .listLevel, .textDelete, .textPaste, .tableFromText, .fieldHyperlink: .range
        case .textInsert, .tableCreate, .pictureInsert, .shapeInsert, .noteInsert, .pageSetup, .pageBreak, .pageHeader, .pageFooter, .pageNumber, .pageHide, .numberRestart,
            .sectionSplit, .sectionFormat, .columnFormat, .columnBreak, .noteFormat, .fieldClickHere, .fieldBookmark: .caret
        case .tableFormat, .tableResize, .tableInsertRows, .tableInsertColumns, .tableDeleteRows, .tableDeleteColumns, .tableResizeRows, .tableResizeColumns, .tableMoveBorder, .tableToText: .table
        case .tableSum, .cellMerge, .cellSplit, .cellFormat, .cellBorder, .tableEqualizeRows, .tableEqualizeColumns: .cells
        case .objectFormat, .objectResize, .objectTurn, .objectOrder, .objectMove, .objectCaption, .objectDelete, .pictureFormat, .pictureCrop, .shapeFormat: .object
        case .fieldFill, .fieldFormat, .fieldRemove: .field
        case .textReplace, .styleCreate, .styleEdit, .styleDelete, .information: .document
        }
    }

    /// 적지 않으면 지금 값을 두지 않는 인자들. 엔진의 도움말(`doocom commands`)이 "적지 않으면"의 뒤에 기본값을 적거나, 묶음을 통째로 받거나, 늘 있어야 한다고 한 것이다. 화면은 손대지 않은 것까지 지금 값을 모두 보낸다.
    var wholes: Set<String> {
        switch self {
        case .pageHide: ["header", "footer", "master_page", "border", "background", "page_number"]
        case .pageNumber: ["place", "number", "dash"]
        case .listBullet: ["character"]
        case .listNumber: ["start", "levels"]
        case .objectCaption: ["caption"]
        case .cellFormat: ["set.hatch"]
        case .tableResizeRows, .tableResizeColumns: ["whole"]
        default: []
        }
    }

    /// 줄이나 칸을 통째로 다루는 명령이면 고른 칸들이 걸친 줄이나 칸
    private func lines(_ state: DocumentState) -> [String: JSONValue] {
        switch self {
        case .tableResizeRows, .tableDeleteRows: TableLines.rows(state)
        case .tableResizeColumns, .tableDeleteColumns: TableLines.columns(state)
        default: [:]
        }
    }

    /// 지금 고른 곳을 가리키는 인자
    func place(_ state: DocumentState) -> [String: JSONValue] {
        let context = state.context
        let table = context.table.map(JSONValue.string)
        return switch target {
        case .range: ["from": .string(state.place.from), "to": .string(state.place.to)]
        case .caret: ["at": .string(state.place.to)]
        case .table: ["table": table].compactMapValues { $0 }.merging(lines(state)) { own, _ in own }
        case .cells: ["table": table, "cells": context.cells.map(JSONValue.string)].compactMapValues { $0 }
        case .object: ["object": context.object.map { .string($0.object) } ?? table].compactMapValues { $0 }
        case .field: ["field": state.field.map { ["at": .string($0.at)] }].compactMapValues { $0 }
        case .document: [:]
        }
    }
}
