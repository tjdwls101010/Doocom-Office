import AppKit
import DesignSystem
import DoocomKit

/// 대화상자 하나를 적은 것. 화면·초점의 차례·명령의 인자가 모두 여기서 나온다.
@MainActor
struct DialogSpec {
    struct Tab {
        let title: String
        /// 칸들이 따로 말하지 않으면 쓰는 자리
        let source: FormSource
        let sections: [Section]
        init(_ title: String, _ source: FormSource, _ sections: [Section]) { (self.title, self.source, self.sections) = (title, source, sections) }
        init(_ title: String, _ command: EngineName, _ sections: [Section]) { self.init(title, .engine(command), sections) }
    }

    struct Section {
        let title: String?
        let rows: [[Field]]
        /// `rows`의 한 줄에 여러 칸을 적으면 옆으로 나란히 놓고, 위아래의 이름과 칸을 맞춘다.
        init(_ title: String? = nil, _ rows: [[Field]]) { (self.title, self.rows) = (title, rows) }
    }

    /// 단추가 할 일을 마친 뒤의 대화상자
    enum Ending {
        case closes
        /// 열어 둔다. 할 말이 있으면 단추 위에 보인다.
        case stays(String? = nil)
    }

    /// 아래 왼쪽의 단추. 키가 없다.
    struct Extra {
        /// 칸의 값에 따라 하는 일이 달라지면 이름도 달라진다.
        let title: @MainActor (FormModel) -> String
        let act: @MainActor (FormModel, DocumentWindowController) throws -> Ending
        /// 지금 할 수 없는 일이면 단추를 두지 않는다.
        let isShown: @MainActor (FormModel) -> Bool

        init(title: String, act: @escaping @MainActor (FormModel, DocumentWindowController) throws -> Ending, isShown: @escaping @MainActor (FormModel) -> Bool = { _ in true }) { self.init(naming: { _ in title }, act: act, isShown: isShown) }
        init(naming title: @escaping @MainActor (FormModel) -> String, act: @escaping @MainActor (FormModel, DocumentWindowController) throws -> Ending, isShown: @escaping @MainActor (FormModel) -> Bool = { _ in true }) { (self.title, self.act, self.isShown) = (title, act, isShown) }
    }

    let title: String
    var width: CGFloat = 460
    let tabs: [Tab]
    var preview: Preview?
    var confirm = "설정"
    /// 칸의 값에 따라 확인이 하는 일이 달라지면 이름도 달라진다.
    var confirmTitle: (@MainActor (FormModel) -> String)?
    /// 이미 한 일이 남는 대화상자는 "닫기"라고 한다.
    var cancel = "취소"
    var extras: [Extra] = []
    /// 확인을 눌렀을 때 부를 명령들. 적지 않으면 손댄 값을 저마다의 명령으로 보낸다. 되돌리기 한 번으로 묶인다.
    var steps: (@MainActor (FormModel) throws -> [EngineCall.Step])?
    /// 명령을 부르지 않는 대화상자가 확인을 눌렀을 때 하는 일
    var act: (@MainActor (FormModel, DocumentWindowController) throws -> Void)?
    /// 확인을 눌러도 닫지 않는다. 거듭 누르는 일이 주된 대화상자의 것이다.
    var staysOpen = false
    /// 본문 옆에 띄우고, 고르는 값을 바로 문서에 입혀 보인다.
    var isLive = false
    /// 창에 붙지 않고 본문 옆에 떠서, 떠 있는 동안에도 본문을 쓸 수 있는가
    var floats = false
    /// 제목 아래에 적는, 무엇에 하는 일인지에 대한 말
    var hint: String?
    /// 새로 만드는 대화상자의 처음 값
    var usual: [FormSource: [String: JSONValue]] = [:]

    /// 값이 바뀔 때마다 다시 그리는 미리보기
    struct Preview {
        let height: CGFloat
        let draw: @MainActor (FormModel, CGRect) -> Void
    }

    /// 칸들이 쓰는 모든 자리
    var sources: Set<FormSource> { Set(tabs.flatMap { tab in [tab.source] + tab.sections.flatMap(\.rows).joined().compactMap(\.source) }) }
}

/// 양식의 칸 하나. `path`는 명령의 인자 안에서의 길이다(`set.underline.kind`).
@MainActor
struct Field {
    typealias Condition = @MainActor (FormScope) -> Bool

    enum Kind {
        case length(MeasureUnit, ClosedRange<Double>, step: Double)
        case number(MeasureUnit, ClosedRange<Double>, step: Double)
        /// 0이면 `"none"`인 수
        /// 앞에서 이어서 세거나(`"none"`) 새 번호로 시작한다.
        case restart(ClosedRange<Double>)
        case choice([(value: JSONValue, title: String)])
        case icons([(value: JSONValue, title: String, icon: Icon)], named: Bool)
        case check
        /// 끄면 `"none"`, 켜면 `on`
        case presence(on: JSONValue)
        /// 선의 종류. 선이 없으면 `path`가 `"none"`이고, 있으면 `path` 안에 `kind`와 색 같은 것이 있다. `on`은 없던 선을 그을 때 종류와 함께 줄 것이다.
        case line(on: JSONValue)
        case color(allowsNone: Bool)
        case font(empty: String)
        /// `isOptional`이면 빈 칸이 "없음"이다.
        case text(placeholder: String, isOptional: Bool)
        case secret
        /// 보기만 하는 값
        case fact(@MainActor (FormModel) -> String)
        case note(String)
        /// 언어마다 다를 수 있는 칸들이 어느 언어의 값을 보일지
        case language
        /// 이 대화상자에만 있는 것
        case custom(@MainActor (FormScope) -> NSView)
    }

    let path: String
    let label: String
    let kind: Kind
    /// 탭의 것과 다른 명령의 값이면 적는다.
    var source: FormSource?
    /// 언어마다 다를 수 있는 값이면, 지금 고른 언어의 것을 보인다.
    var isPerLanguage = false
    /// 다른 칸의 값에 따라 켜고 끈다. 자기 자리의 값을 본다.
    var enabled: Condition?
    var width: CGFloat?
    /// 값이 섞인 수 칸에서 화살표가 시작할 값. 없으면 0이거나 0에 가장 가까운 끝이다.
    var usual: Double?

    /// 글에 섞인 부호와 화면에 보일 이름
    var pieces: [(code: String, name: String)] = []

    func showing(_ pieces: [(code: String, name: String)]) -> Field {
        var own = self
        own.pieces = pieces
        return own
    }

    /// 이 값들에서 0.05 안으로 벗어난 것은 그 값으로 보인다. 손대지 않으면 문서의 값은 그대로다.
    var nominal: [Double] = []

    func near(_ values: [Double]) -> Field {
        var own = self
        own.nominal = values
        return own
    }

    static func nominal(_ value: Double, among values: [Double]) -> Double { values.first { abs($0 - value) < 0.05 } ?? value }

    /// 다른 명령의 값
    func from(_ command: EngineName) -> Field { from(.engine(command)) }
    func from(_ source: FormSource) -> Field {
        var own = self
        own.source = source
        return own
    }

    static func length(_ path: String, _ label: String, _ unit: MeasureUnit, _ range: ClosedRange<Double>, step: Double = 1, usual: Double? = nil, if enabled: Condition? = nil) -> Field {
        Field(path: path, label: label, kind: .length(unit, range, step: step), enabled: enabled, usual: usual)
    }
    static func number(_ path: String, _ label: String, _ unit: MeasureUnit, _ range: ClosedRange<Double>, step: Double = 1, usual: Double? = nil, if enabled: Condition? = nil) -> Field {
        Field(path: path, label: label, kind: .number(unit, range, step: step), enabled: enabled, usual: usual)
    }
    static func restart(_ path: String, _ label: String, if enabled: Condition? = nil) -> Field { Field(path: path, label: label, kind: .restart(1...65535), enabled: enabled) }
    static func perLanguage(_ path: String, _ label: String, _ range: ClosedRange<Double>, usual: Double = 0) -> Field { Field(path: path, label: label, kind: .number(.percent, range, step: 1), isPerLanguage: true, usual: usual) }
    static func choice(_ path: String, _ label: String, _ options: [(String, String)], if enabled: Condition? = nil) -> Field {
        Field(path: path, label: label, kind: .choice(options.map { (.string($0.0), $0.1) }), enabled: enabled)
    }
    static func icons(_ path: String, _ label: String, _ options: [(JSONValue, String, Icon)], named: Bool = false, if enabled: Condition? = nil) -> Field { Field(path: path, label: label, kind: .icons(options, named: named), enabled: enabled) }
    static func check(_ path: String, _ label: String, if enabled: Condition? = nil) -> Field { Field(path: path, label: label, kind: .check, enabled: enabled) }
    static func presence(_ path: String, _ label: String, on: JSONValue) -> Field { Field(path: path, label: label, kind: .presence(on: on)) }
    static func line(_ path: String, _ label: String, on: JSONValue = ["width": "0.12mm", "color": "#000000"], if enabled: Condition? = nil) -> Field { Field(path: path, label: label, kind: .line(on: on), enabled: enabled) }
    /// 문서가 아는 열여섯 굵기 가운데 하나
    static func lineWidth(_ path: String, _ label: String, if enabled: Condition? = nil) -> Field {
        .choice(path + ".width", label, Dialogs.lineWidths.map { ("\($0)mm", "\($0) mm") }, if: enabled ?? { $0.isOn(path) })
    }
    static func color(_ path: String, _ label: String, allowsNone: Bool = false, if enabled: Condition? = nil) -> Field { Field(path: path, label: label, kind: .color(allowsNone: allowsNone), enabled: enabled) }
    static func font(_ path: String, _ label: String, empty: String, isPerLanguage: Bool = false, width: CGFloat) -> Field {
        Field(path: path, label: label, kind: .font(empty: empty), isPerLanguage: isPerLanguage, width: width)
    }
    static func text(_ path: String, _ label: String, placeholder: String = "", isOptional: Bool = false, width: CGFloat? = nil, if enabled: Condition? = nil) -> Field {
        Field(path: path, label: label, kind: .text(placeholder: placeholder, isOptional: isOptional), enabled: enabled, width: width)
    }
    static func fact(_ label: String, _ text: @escaping @MainActor (FormModel) -> String) -> Field { Field(path: "", label: label, kind: .fact(text)) }
    static func note(_ text: String) -> Field { Field(path: "", label: "", kind: .note(text)) }
    static let language = Field(path: "", label: "언어", kind: .language)
    /// 이름을 주면 다른 칸들과 같은 줄에 맞춰 놓는다. 이름이 없으면 한 줄을 다 쓴다.
    static func custom(_ label: String, _ make: @escaping @MainActor (FormScope) -> NSView) -> Field { Field(path: "", label: label, kind: .custom(make)) }
    static func custom(_ make: @escaping @MainActor (FormScope) -> NSView) -> Field { custom("", make) }
}
