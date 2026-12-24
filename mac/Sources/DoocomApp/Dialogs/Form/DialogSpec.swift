import AppKit
import DesignSystem
import DoocomKit

/// 대화상자 하나를 적은 것. 화면·초점의 차례·명령의 인자가 모두 여기서 나온다.
@MainActor
struct DialogSpec {
    struct Tab {
        let title: String
        let command: EngineName
        let sections: [Section]
        init(_ title: String, _ command: EngineName, _ sections: [Section]) { (self.title, self.command, self.sections) = (title, command, sections) }
    }

    struct Section {
        let title: String?
        let rows: [[Field]]
        /// `rows`의 한 줄에 여러 칸을 적으면 옆으로 나란히 놓고, 위아래의 이름과 칸을 맞춘다.
        init(_ title: String? = nil, _ rows: [[Field]]) { (self.title, self.rows) = (title, rows) }
    }

    /// 확인을 눌렀을 때 하는 일
    enum Submit {
        /// 손댄 값을 명령으로 보낸다.
        case engine(Target)
        case custom(@MainActor (FormModel, DocumentWindowController) throws -> Void)
    }

    /// 아래 왼쪽의 단추. 참을 주면 대화상자를 닫는다.
    struct Extra {
        let title: String
        let act: @MainActor (FormModel, DocumentWindowController) throws -> Bool
    }

    let title: String
    var width: CGFloat = 460
    let tabs: [Tab]
    var preview: Preview?
    var confirm = "설정"
    var extras: [Extra] = []
    var submit: Submit = .engine(.range)
    /// 새로 만드는 것이라 처음 값도 모두 보내야 하면 적는다.
    var usual: [String: JSONValue] = [:]

    /// 값이 바뀔 때마다 다시 그리는 미리보기
    struct Preview {
        let height: CGFloat
        let draw: @MainActor (FormModel, CGRect) -> Void
    }
}

/// 양식의 칸 하나
@MainActor
struct Field {
    enum Kind {
        case number(MeasureUnit, ClosedRange<Double>, step: Double)
        case choice([ChoiceField.Option])
        case icons([IconPicker.Option])
        case check
        case color(allowsNone: Bool)
        case font(empty: String)
        case text(placeholder: String)
        case secret
        /// 보기만 하는 값
        case fact(@MainActor (FormModel) -> String)
        case note(String)
        /// 언어마다 다를 수 있는 칸들이 어느 언어의 값을 보일지
        case language
        /// 이 대화상자에만 있는 것
        case custom(@MainActor (FormScope) -> NSView)
    }

    let key: String
    let label: String
    let kind: Kind
    /// 언어마다 다를 수 있는 값이면, 지금 고른 언어의 것을 보인다.
    var isPerLanguage = false
    /// 다른 칸의 값에 따라 켜고 끈다.
    var enabled: (@MainActor (FormScope) -> Bool)?
    var width: CGFloat?

    static func number(_ key: String, _ label: String, _ unit: MeasureUnit, _ range: ClosedRange<Double>, step: Double = 1, if enabled: (@MainActor (FormScope) -> Bool)? = nil) -> Field {
        Field(key: key, label: label, kind: .number(unit, range, step: step), enabled: enabled)
    }
    static func perLanguage(_ key: String, _ label: String, _ range: ClosedRange<Double>) -> Field {
        Field(key: key, label: label, kind: .number(.percent, range, step: 1), isPerLanguage: true)
    }
    static func choice(_ key: String, _ label: String, _ options: [(String, String)], if enabled: (@MainActor (FormScope) -> Bool)? = nil) -> Field {
        Field(key: key, label: label, kind: .choice(options.map { .init($0.0, $0.1) }), enabled: enabled)
    }
    static func icons(_ key: String, _ label: String, _ options: [(String, String, Icon)]) -> Field {
        Field(key: key, label: label, kind: .icons(options.map { .init($0.0, $0.1, $0.2) }))
    }
    static func check(_ key: String, _ label: String, if enabled: (@MainActor (FormScope) -> Bool)? = nil) -> Field { Field(key: key, label: label, kind: .check, enabled: enabled) }
    static func color(_ key: String, _ label: String, allowsNone: Bool = false, if enabled: (@MainActor (FormScope) -> Bool)? = nil) -> Field {
        Field(key: key, label: label, kind: .color(allowsNone: allowsNone), enabled: enabled)
    }
    static func text(_ key: String, _ label: String, placeholder: String = "", width: CGFloat? = nil) -> Field { Field(key: key, label: label, kind: .text(placeholder: placeholder), width: width) }
    static func fact(_ label: String, _ text: @escaping @MainActor (FormModel) -> String) -> Field { Field(key: "", label: label, kind: .fact(text)) }
    static func note(_ text: String) -> Field { Field(key: "", label: "", kind: .note(text)) }
    static let language = Field(key: "", label: "언어", kind: .language)
    static func custom(_ make: @escaping @MainActor (FormScope) -> NSView) -> Field { Field(key: "", label: "", kind: .custom(make)) }
}
