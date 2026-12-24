import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 대화상자마다 엔진이 줄 만한 값. 열쇠는 `REQUIRES.md`에 적은 인자와 같다.
@MainActor
enum SampleValues {
    static let all: [EngineName: Properties] = [
        .charShape: Properties(DocumentState.sample.char!.values.merging(["font": ["hangul": "함초롬바탕", "latin": "Times New Roman"], "underline": true, "shade": "none", "relief": "none", "emphasis": "none", "shadow_kind": "drop", "underline_position": "bottom", "underline_kind": "solid", "strike_kind": "solid"]) { $1 }),
        .paraShape: Properties(DocumentState.sample.para!.values.merging(["break_hangul": "letter", "break_latin": "word", "condense": 100, "vertical_align": "baseline", "widow_orphan": true]) { $1 }),
        .paraTabs: Properties(["tabs": [["at_pt": 80, "kind": "left", "leader": "none"], ["at_pt": 420, "kind": "right", "leader": "dot"]], "auto_left": true]),
        .paraBorder: Properties(["borders": ["bottom": ["kind": "solid", "width_mm": 0.5, "color": "#1f5fbf"]], "fill": "#f2f2f2", "gap_left_mm": 1, "gap_right_mm": 1, "gap_top_mm": 0.5, "gap_bottom_mm": 0.5]),
        .styleApply: Properties(["name": "개요 1"]),
        .paraNumbering: Properties(["kind": "bullet", "bullet": "●", "level": 1, "start": 1]),
        .tableProperties: Properties(["width_mm": 150, "height_mm": 42.3, "page_break": "row", "repeat_header": true, "padding_left_mm": 1.8, "padding_right_mm": 1.8, "padding_top_mm": 0.5, "padding_bottom_mm": 0.5, "cell_gap_mm": 0]),
        .cellProperties: Properties(["width_mm": 37.5, "height_mm": 14.1, "vertical_align": "center", "direction": "horizontal", "own_padding": false, "is_header": .null]),
        .cellBorder: Properties(["borders": .object(Dictionary(uniqueKeysWithValues: ["left", "right", "top", "bottom", "vertical", "horizontal"].map { ($0, ["kind": "solid", "width_mm": 0.12, "color": "#000000"]) })), "fill": "#eaf1fb", "pattern": "none", "scope": "block"]),
        .objectProperties: Properties(["width_mm": 82.5, "height_mm": 46, "lock_ratio": true, "rotation": 0, "treat_as_char": false, "wrap": "square", "horizontal_base": "column", "horizontal_align": "left", "x_mm": 0, "vertical_base": "paragraph", "vertical_align": "top", "y_mm": 3, "keep_in_page": true, "margin_left_mm": 0, "margin_right_mm": 0, "margin_top_mm": 0, "margin_bottom_mm": 0, "caption_side": "bottom", "caption_gap_mm": 3, "effect": "none", "opacity": 100, "brightness": 0, "contrast": 0, "crop_left_mm": 0, "crop_right_mm": 0, "crop_top_mm": 0, "crop_bottom_mm": 0, "line_kind": "solid", "line_width_mm": 0.1, "line_color": "#000000", "fill": "#ffffff"]),
        .pageSetup: Properties(["width_mm": 210, "height_mm": 297, "orientation": "portrait", "binding": "single", "top_mm": 20, "bottom_mm": 15, "left_mm": 30, "right_mm": 30, "header_mm": 15, "footer_mm": 15, "gutter_mm": 0, "scope": "section"]),
        .pageSection: Properties(["start_kind": "continue", "figure_start": 0, "table_start": 0, "hide_header": true, "direction": "horizontal", "default_tab_pt": 40]),
        .pageColumns: Properties(["count": 2, "gap_mm": 8, "kind": "newspaper", "equal_width": true, "line_kind": "solid", "line_color": "#7f7f7f", "scope": "section"]),
        .pageNumber: Properties(["position": "bottom-center", "format": "1", "dash": true, "start": 1]),
        .noteShape: Properties(["footnote_format": "1", "footnote_restart": "continue", "footnote_after": ")", "footnote_line_kind": "solid", "footnote_line_color": "#000000", "footnote_line_length_mm": 50, "footnote_line_width_mm": 0.1, "footnote_above_mm": 3, "footnote_below_mm": 2, "footnote_between_mm": 1, "footnote_place": "each", "endnote_format": "i", "endnote_place": "document"]),
        .replace: Properties(["query": "추진 계획", "replacement": "추진 방안"]),
        .information: Properties(["format": "hwpx", "protection": "password", "paragraphs": 214, "sections": 2, "objects": ["표": 14, "그림·도형": 6, "각주·미주": 9, "머리말·꼬리말": 2], "title": "2026년 사업 추진 계획", "author": "기획조정실"]),
    ]
}

/// 대화상자가 다 보이고, 키보드로 돌고, 손댄 것만 보내는가
@MainActor
struct DialogTests {
    private let host = FakeHost()

    private func view(_ id: DialogID, _ appearance: NSAppearance.Name = .aqua, state: DocumentState = .sample) -> DialogView {
        let spec = Dialogs.spec(id, state)
        let view = DialogView(spec, model: FormModel(state: state, values: SampleValues.all), fonts: host.fonts)
        view.appearance = NSAppearance(named: appearance)
        view.layoutSubtreeIfNeeded()
        return view
    }

    @Test("모든 대화상자의 모든 탭이 잘리거나 겹치지 않는다", arguments: DialogID.allCases)
    func fits(id: DialogID) throws {
        var state = DocumentState.sample
        state.context.object = .init(at: "s1/p5/o1", kind: "picture")
        for (look, appearance) in Screen.appearances {
            let own = view(id, appearance, state: state)
            for index in 0..<own.tabCount {
                own.select(index)
                #expect(Screen.faults(in: own).isEmpty, "\(id) \(index): \(Screen.faults(in: own))")
                try Screen.shoot(own, "대화상자-\(id.rawValue)-\(index + 1)-\(look)")
            }
        }
    }

    @Test("Tab만으로 모든 칸과 단추를 한 바퀴 돈다", arguments: DialogID.allCases)
    func keyboard(id: DialogID) {
        let own = view(id)
        for index in 0..<own.tabCount {
            own.select(index)
            let stops = own.stops
            #expect(Set(stops.map(ObjectIdentifier.init)).count == stops.count)
            #expect(stops.contains(own.confirm) && stops.contains(own.cancel))
            for stop in stops where (stop as? NSControl)?.isEnabled ?? true { #expect(stop.acceptsFirstResponder, "\(id) \(index): \(type(of: stop))에 초점이 가지 않는다") }
            var seen: Set<ObjectIdentifier> = []
            var here: NSView? = stops.first
            while let view = here, seen.insert(ObjectIdentifier(view)).inserted { here = view.nextKeyView }
            #expect(seen.isSuperset(of: stops.map(ObjectIdentifier.init)), "\(id) \(index): 한 바퀴에 빠진 칸이 있다")
        }
        #expect(own.confirm.keyEquivalent == "\r" && own.cancel.keyEquivalent == "\u{1b}")
    }

    @Test("모든 칸에 화면을 읽어 줄 이름이 있다", arguments: DialogID.allCases)
    func names(id: DialogID) {
        let own = view(id)
        for index in 0..<own.tabCount {
            own.select(index)
            for stop in own.stops { #expect(stop.accessibilityLabel()?.isEmpty == false || stop.accessibilityTitle()?.isEmpty == false, "\(id) \(index): \(type(of: stop))") }
        }
    }

    @Test("손대지 않은 값은 보내지 않는다")
    func onlyChanges() {
        let model = FormModel(state: .sample, values: SampleValues.all)
        #expect(model.calls.isEmpty)
        let scope = model.scope(.paraShape)
        scope.set("left_pt", 20)
        scope.set("align", "justify")
        #expect(model.calls.count == 1)
        #expect(model.calls.first?.0 == .paraShape)
        #expect(model.calls.first?.1 == ["left_pt": 20], "같은 값을 다시 고른 것은 바꾼 것이 아니다")
    }

    @Test("새로 만드는 대화상자는 처음 값도 모두 보낸다")
    func startingValues() throws {
        let spec = Dialogs.spec(.createTable, .sample)
        let model = FormModel(state: .sample)
        _ = DialogView(spec, model: model, fonts: host.fonts)
        let params = try #require(model.calls.first?.1)
        #expect(params["rows"] == 3 && params["columns"] == 4 && params["treat_as_char"] == true)
    }

    @Test("한 언어의 글꼴만 바꾸면 나머지 언어는 그대로다")
    func perLanguage() {
        let model = FormModel(state: .sample, values: [.charShape: Properties(["font": "함초롬바탕", "ratio": ["hangul": 90, "latin": 100]])])
        let scope = model.scope(.charShape)
        #expect(scope.value("font", language: "latin") == "함초롬바탕")
        #expect(scope.value("ratio", language: "all") == .null, "언어마다 다르면 대표 값은 섞인 것이다")
        scope.set("font", "Arial", language: "latin")
        #expect(model.calls.first?.1["font"]?["latin"] == "Arial")
        #expect(model.calls.first?.1["font"]?["hangul"] == "함초롬바탕")
        scope.set("font", "맑은 고딕", language: "all")
        #expect(model.calls.first?.1["font"] == "맑은 고딕")
    }

    @Test("실패의 이유는 대화상자 안에 보인다")
    func problems() {
        let own = view(.bookmark)
        let before = own.fittingSize.height
        own.explain("책갈피의 이름을 넣어 주세요")
        #expect(own.fittingSize.height > before)
    }
}
