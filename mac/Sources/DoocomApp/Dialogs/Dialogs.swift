import DesignSystem
import DoocomKit

/// 대화상자의 내용은 하는 일이 가까운 것끼리 파일을 나눠 이 아래에 더한다.
@MainActor
enum Dialogs {
    static func spec(_ id: DialogID, _ state: DocumentState, _ session: EngineSession) -> DialogSpec {
        /// 물을 때마다 문서를 훑으므로 쓰는 대화상자만 묻는다.
        var bookmarks: [String] { session.fields.filter(\.isBookmark).map(\.name) }
        return switch id {
        case .charShape: charShape
        case .paraShape: paraShape
        case .tabs: tabs
        case .paraBorder: paraBorder
        case .styles: styles(state)
        case .numbering: numbering(state)
        case .createTable: createTable(state)
        case .table: table
        case .cellBorder: cellBorder
        case .splitCell: splitCell(state)
        case .insertLines: insertLines
        case .deleteLines: deleteLines
        case .insertPicture: insertPicture
        case .object: object(state, answers: { (try? session.properties(of: $0.rawValue)) != nil })
        case .pageSetup: pageSetup
        case .section: section
        case .columns: columns(state)
        case .headerFooter: headerFooter(session, state)
        case .pageNumber: pageNumber(canRestart: (try? session.properties(of: EngineName.numberRestart.rawValue)) != nil)
        case .hide: hide(canHide: (try? session.properties(of: EngineName.pageHide.rawValue)) != nil)
        case .noteShape: noteShape
        case .replace: replace
        case .goTo: goTo(state, bookmarks: bookmarks)
        case .characters: characters
        case .clickHere: clickHere
        case .bookmark: bookmark(state)
        case .hyperlink: hyperlink(state, bookmarks: bookmarks)
        case .editClickHere: editClickHere
        case .editBookmark: editBookmark
        case .editHyperlink: editHyperlink(state, bookmarks: bookmarks)
        case .pasteSpecial: pasteSpecial
        case .password: password(isLocked: session.summary?.protection == "password")
        case .information: information(isLocked: !state.engine.editable)
        }
    }

    // MARK: 여러 대화상자가 함께 쓰는 것

    static let lineKinds = [
        ("solid", "실선"), ("dash", "파선"), ("dot", "점선"), ("dash_dot", "일점쇄선"), ("dash_dot_dot", "이점쇄선"), ("long_dash", "긴 파선"), ("circle", "원형 점선"), ("double", "두 줄"),
        ("thin_thick", "가는 줄·굵은 줄"), ("thick_thin", "굵은 줄·가는 줄"), ("thin_thick_thin", "가는·굵은·가는 줄"), ("wave", "물결"), ("double_wave", "두 줄 물결"),
        ("thick3d", "굵은 입체"), ("thick3d_reversed", "굵은 입체(반대)"), ("thin3d", "가는 입체"), ("thin3d_reversed", "가는 입체(반대)"),
    ]
    static let lineWidths = [0.1, 0.12, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.7, 1, 1.5, 2, 3, 4, 5].map { $0 == $0.rounded() ? String(Int($0)) : String($0) }
    static let numberFormats = [
        ("digit", "1, 2, 3"), ("circled_digit", "①, ②, ③"), ("roman_capital", "I, II, III"), ("roman_small", "i, ii, iii"), ("latin_capital", "A, B, C"), ("latin_small", "a, b, c"),
        ("circled_latin_capital", "Ⓐ, Ⓑ, Ⓒ"), ("circled_latin_small", "ⓐ, ⓑ, ⓒ"), ("hangul_syllable", "가, 나, 다"), ("circled_hangul_syllable", "㉮, ㉯, ㉰"), ("hangul_jamo", "ㄱ, ㄴ, ㄷ"),
        ("circled_hangul_jamo", "㉠, ㉡, ㉢"), ("hangul_phonetic", "일, 이, 삼"), ("ideograph", "一, 二, 三"), ("circled_ideograph", "㊀, ㊁, ㊂"), ("ten_stems", "갑, 을, 병"), ("ten_stems_hanja", "甲, 乙, 丙"),
    ]

    /// 네 변의 길이
    static func sides(_ path: String, _ unit: MeasureUnit = .millimeter, _ range: ClosedRange<Double> = 0...100, if enabled: Field.Condition? = nil) -> [[Field]] {
        [
            [.length("\(path).left", "왼쪽", unit, range, step: 0.5, if: enabled), .length("\(path).right", "오른쪽", unit, range, step: 0.5, if: enabled)],
            [.length("\(path).top", "위", unit, range, step: 0.5, if: enabled), .length("\(path).bottom", "아래", unit, range, step: 0.5, if: enabled)],
        ]
    }
}
