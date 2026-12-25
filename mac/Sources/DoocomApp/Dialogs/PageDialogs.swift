import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    /// 이름난 용지의 크기(mm). ISO 216과 JIS P 0138, 미국 용지의 규격이다.
    private static let papers: [(key: String, name: String, size: (Double, Double)?)] = [
        ("a4", "A4 (210 × 297 mm)", (210, 297)), ("a3", "A3 (297 × 420 mm)", (297, 420)), ("a5", "A5 (148 × 210 mm)", (148, 210)), ("b4", "B4 (257 × 364 mm)", (257, 364)),
        ("b5", "B5 (182 × 257 mm)", (182, 257)), ("letter", "레터 (215.9 × 279.4 mm)", (215.9, 279.4)), ("legal", "리걸 (215.9 × 355.6 mm)", (215.9, 355.6)), ("custom", "직접 정하기", nil),
    ]

    /// 문서는 길이를 1/7200인치로 적어 A4의 길이가 296.99mm가 된다. 용지 이름의 값으로 보인다.
    static let paperSides = papers.compactMap(\.size).flatMap { [$0.0, $0.1] }

    static let pageSetup = DialogSpec(
        title: "편집 용지", width: 460,
        tabs: [.init("", .pageSetup, [
            .init("용지", [
                [.custom("종류", paperKind)],
                [.length("set.width", "너비", .millimeter, 10...1500).near(paperSides), .length("set.height", "길이", .millimeter, 10...1500).near(paperSides)],
                [.custom("방향", orientation), .choice("set.binding", "제본", [("left", "한쪽"), ("facing", "맞쪽"), ("top", "위로")])],
            ]),
            .init("여백", [
                [.length("set.top", "위쪽", .millimeter, 0...500), .length("set.bottom", "아래쪽", .millimeter, 0...500)],
                [.length("set.left", "왼쪽", .millimeter, 0...500), .length("set.right", "오른쪽", .millimeter, 0...500)],
                [.length("set.header", "머리말", .millimeter, 0...500), .length("set.footer", "꼬리말", .millimeter, 0...500)],
                [.length("set.gutter", "제본 여백", .millimeter, 0...500)],
            ]),
            .init("바꿀 곳", [[.choice("scope", "범위", [("section", "지금 구역"), ("document", "문서 전체"), ("from_here", "여기부터 새 구역으로")]).from(.local)]]),
        ])],
        preview: .init(height: 128, draw: drawPaper),
        steps: { model in
            guard var params = model.arguments(.engine(.pageSetup)) else { return [] }
            // 방향이 바뀌면 엔진은 적지 않은 너비와 길이를 서로 바꾼다. 하나라도 고쳐 쳤으면 보이는 둘을 모두 적는다.
            if params["set"]?["landscape"] != nil, !model.changed(.engine(.pageSetup)).isDisjoint(with: ["set.width", "set.height"]) {
                for side in ["width", "height"] { params["set"]?.set(side, model.scope(.engine(.pageSetup))["set.\(side)"] ?? .null) }
            }
            let scope = model.scope(.local).string("scope")
            if scope == "document" { params["whole_document"] = true }
            guard scope == "from_here" else { return [(.pageSetup, params)] }
            // 나눈 뒤 커서의 문단은 새 구역에 있다.
            params["at"] = .string(model.state.place.to)
            return [(.sectionSplit, [:]), (.pageSetup, params)]
        },
        isLive: true,
        usual: [.local: ["scope": "section"]]
    )

    /// 방향을 바꾸면 엔진이 너비와 길이를 서로 바꾼다. 보이는 숫자도 그렇게 바꾸되, 사용자가 고친 것으로는 치지 않는다.
    private static func orientation(_ scope: FormScope) -> NSView {
        let own = IconPicker("용지 방향", [.init("portrait", "세로", .symbol("rectangle.portrait")), .init("landscape", "가로", .symbol("rectangle"))], named: true) { new in
            let wide = new == "landscape"
            guard scope.bool("set.landscape") != wide else { return }
            let (width, height) = (scope["set.width"] ?? .null, scope["set.height"] ?? .null)
            scope.set("set.landscape", .bool(wide))
            scope.show("set.width", height)
            scope.show("set.height", width)
        }
        scope.model.watch { own.show(scope.bool("set.landscape") ? "landscape" : "portrait") }
        return own
    }

    private static func paperKind(_ scope: FormScope) -> NSView {
        let own = ChoiceField("용지 종류", papers.map { .init($0.key, $0.name) }) { key in
            guard let size = papers.first(where: { $0.key == key })?.size else { return }
            let isWide = scope.bool("set.landscape")
            scope.set("set.width", .millimeters(isWide ? size.1 : size.0))
            scope.set("set.height", .millimeters(isWide ? size.0 : size.1))
        }
        scope.model.watch { [weak own] in
            let (width, height) = (millimeters(scope, "width"), millimeters(scope, "height"))
            let (short, long) = (min(width, height), max(width, height))
            own?.show(papers.first { paper in paper.size.map { abs($0.0 - short) < 0.6 && abs($0.1 - long) < 0.6 } ?? false }?.key ?? "custom")
        }
        return own
    }

    private static func millimeters(_ scope: FormScope, _ key: String) -> Double { scope["set.\(key)"]?.length(in: .millimeter) ?? 0 }

    private static func drawPaper(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.engine(.pageSetup))
        let (width, height) = (max(1, millimeters(scope, "width")), max(1, millimeters(scope, "height")))
        let scale = min(rect.height / height, rect.width / width)
        let paper = CGRect(x: rect.midX - width * scale / 2, y: rect.minY, width: width * scale, height: height * scale)
        let (left, right) = (millimeters(scope, "left") * scale, millimeters(scope, "right") * scale)
        // 본문은 위쪽 여백에 머리말 자리를 더한 곳에서 시작한다.
        let top = (millimeters(scope, "top") + millimeters(scope, "header")) * scale
        let bottom = (millimeters(scope, "bottom") + millimeters(scope, "footer")) * scale
        let body = CGRect(x: paper.minX + left, y: paper.minY + top, width: max(0, paper.width - left - right), height: max(0, paper.height - top - bottom))
        NSColor(white: 0.965, alpha: 1).setFill()
        paper.fill()
        NSColor(white: 0.60, alpha: 1).setStroke()
        NSBezierPath(rect: paper.insetBy(dx: 0.5, dy: 0.5)).stroke()
        NSColor(srgbRed: 0.16, green: 0.42, blue: 0.86, alpha: 0.13).setFill()
        body.fill()
        NSColor(white: 0.55, alpha: 1).setFill()
        for y in stride(from: body.minY + 4, to: body.maxY - 3, by: 6) { CGRect(x: body.minX + 3, y: y, width: max(0, body.width - 6), height: 1.5).fill() }
    }

    static let section = DialogSpec(
        title: "구역", width: 460,
        tabs: [.init("", .sectionFormat, [
            .init("시작 번호", [
                // 홀수나 짝수에서 시작하기와 시작 쪽 번호는 함께 정할 수 없다.
                [.choice("set.starts_on", "구역의 첫 쪽", [("every", "어느 쪽이나"), ("odd", "홀수 쪽에서"), ("even", "짝수 쪽에서")], if: { $0["set.page_start"] == "none" })],
                [.restart("set.page_start", "쪽", if: { $0.string("set.starts_on", "every") == "every" })],
                [.restart("set.figure_start", "그림")], [.restart("set.table_start", "표")], [.restart("set.equation_start", "수식")],
            ]),
            .init("첫 쪽에서 감추기", [[.check("set.hide_header", "머리말"), .check("set.hide_footer", "꼬리말"), .check("set.hide_page_number", "쪽 번호"), .check("set.hide_master_page", "바탕쪽")]]),
            .init("보이는 쪽", [[.choice("set.border", "쪽 테두리", shownOn), .choice("set.background", "쪽 배경", shownOn)]]),
            .init("그 밖에", [
                [.check("set.hide_empty_lines", "각 쪽의 첫머리에 오는 빈 줄 감추기")],
                [.choice("set.direction", "글 방향", [("horizontal", "가로쓰기"), ("vertical", "세로쓰기(영문 눕힘)"), ("vertical_upright", "세로쓰기(영문 세움)")])], [.length("set.default_tab", "기본 탭 간격", .point, 1...500)],
            ]),
        ])]
    )

    private static let shownOn = [("every_page", "모든 쪽"), ("except_first", "첫 쪽만 빼고"), ("only_first", "첫 쪽에만")]

    static func columns(_ state: DocumentState) -> DialogSpec {
        let several: Field.Condition = { $0.number("set.count", 1) > 1 }
        return DialogSpec(
            title: "단", width: 460,
            tabs: [.init("", .columnFormat, [
                .init("단", [
                    [.number("set.count", "개수", .count, 1...255), .length("set.gap", "사이 간격", .millimeter, 0...200, if: several)],
                    [.choice("set.kind", "글이 흐르는 법", [("normal", "왼쪽 단부터 채우기"), ("balanced", "단의 높이를 고르게"), ("parallel", "단마다 따로")], if: several)],
                    [.choice("set.order", "차례", [("from_left", "왼쪽부터"), ("from_right", "오른쪽부터"), ("mirrored", "맞쪽")], if: several)],
                ]),
                .init("구분선", [[.line("set.line", "종류", if: several), .lineWidth("set.line", "굵기")], [.color("set.line.color", "색", if: { $0.isOn("set.line") })]]),
                .init("바꿀 곳", [[.choice("scope", "범위", [("here", "지금 단 설정이 시작한 곳부터"), ("from_here", "커서가 있는 문단부터")]).from(.local)]]),
            ])],
            preview: .init(height: 108, draw: drawColumns),
            steps: { model in
                guard var params = model.arguments(.engine(.columnFormat)) else { return [] }
                if model.scope(.local).string("scope") == "from_here" { params["at"] = .string(state.place.to) }
                return [(.columnFormat, params)]
            },
            usual: [.local: ["scope": "here"]]
        )
    }

    private static func drawColumns(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.engine(.columnFormat))
        let count = min(max(1, Int(scope.number("set.count", 1))), 12)
        let area = CGRect(x: rect.midX - 90, y: rect.minY, width: 180, height: rect.height)
        let gap = count > 1 ? min((scope["set.gap"]?.length(in: .millimeter) ?? 8) * 1.2, 150 / Double(count)) : 0
        let width = (area.width - gap * Double(count - 1)) / Double(count)
        for index in 0..<count {
            let x = area.minX + Double(index) * (width + gap)
            NSColor(white: 0.55, alpha: 1).setFill()
            // 마지막 단은 글이 끝나 짧다. 높이를 고르게 하면 모두 같다.
            let isLast = index == (scope.string("set.order") == "from_right" ? 0 : count - 1)
            let part = scope.string("set.kind") == "balanced" ? 0.72 : isLast && count > 1 ? 0.45 : 1
            for y in stride(from: area.minY + 2, to: area.minY + area.height * part, by: 7) { CGRect(x: x, y: y, width: width, height: 2.5).fill() }
            if index > 0, scope.isOn("set.line") {
                (NSColor(hex: scope.string("set.line.color")) ?? .black).setFill()
                CGRect(x: x - gap / 2, y: area.minY, width: 1, height: area.height).fill()
            }
        }
    }

    // MARK: 머리말과 꼬리말

    static func headerFooter(_ session: EngineSession, _ state: DocumentState) -> DialogSpec {
        let here = paragraph(forNew: session, state)
        let tabs = [RunningTab(kind: .header, "머리말", .pageHeader), RunningTab(kind: .footer, "꼬리말", .pageFooter)]
        let known = session.runningTexts(onPage: state.engine.page - 1, at: here)
        for tab in tabs { tab.known = known.filter { $0.kind == tab.kind } }
        func enter(_ own: RunningText, _ owner: DocumentWindowController) throws {
            // 엔진은 처음 자리를 물을 때 커서를 보일 쪽을 정한다. 화면을 다시 그리면 그때 보이던 쪽으로 정해지므로 먼저 묻는다.
            owner.session.look(atPage: state.engine.page - 1)
            try owner.session.select(from: "\(own.object)/p1", to: "\(own.object)/p1")
            _ = owner.session.caret
            owner.session.move(toOffset: owner.session.paragraphText.utf16.count, extending: false)
            owner.pageView.refresh()
        }
        return DialogSpec(
            title: "머리말·꼬리말", width: 440,
            tabs: tabs.map(\.spec),
            confirmTitle: { switch tabs[$0.tab].plan($0) { case .make: "만들기"; case .change: "바꾸기"; case .enter: "들어가 고치기" } },
            extras: [
                .init(title: "들어가 고치기", act: { model, owner in
                    if let own = tabs[model.tab].existing(model) { try enter(own, owner) }
                    return .closes
                }, isShown: { if case .change = tabs[$0.tab].plan($0) { true } else { false } }),
                .init(title: "지우기", act: { model, owner in
                    if let own = tabs[model.tab].existing(model) { try owner.runThrowing(EngineCall(.objectDelete, with: ["object": .string(own.object)]).named(own.kind == .header ? "머리말 지우기" : "꼬리말 지우기")) }
                    return .closes
                }, isShown: { tabs[$0.tab].existing($0) != nil }),
            ],
            act: { model, owner in
                let current = tabs[model.tab]
                // 다른 장에 써 둔 것도 함께 넣는다. 지금 장의 것이 뒤에 와야 커서가 거기로 간다.
                let steps = tabs.filter { $0 !== current }.compactMap { $0.step(model, at: here, isCurrent: false) } + [current.step(model, at: here, isCurrent: true)].compactMap { $0 }
                if !steps.isEmpty { try owner.runThrowing(EngineCall(steps.map(\.0)) { _ in steps }) }
                if case .enter(let own) = current.plan(model) { try enter(own, owner) }
            },
            usual: [.local: Dictionary(uniqueKeysWithValues: tabs.flatMap(\.usual))]
        )
    }

    /// 새 머리말을 달 본문의 문단. 표의 칸에 있으면 그 표가 놓인 문단이다. 머리말을 고치는 중이면 그것이 달린 문단은 앞쪽에 있을 수 있으므로, 보고 있는 쪽에서 시작하는 첫 문단이다.
    private static func paragraph(forNew session: EngineSession, _ state: DocumentState) -> String {
        let own = state.place.to.split(separator: "@")[0].split(separator: "/")
        let page = state.engine.page - 1
        if session.repeated(onPage: page) != nil {
            let body = { (page: Int) in page < 0 ? [] : session.paragraphs(onPages: page...page).map(\.at).filter { $0.split(separator: "/").count == 2 } }
            let before = Set(body(page - 1))
            if let first = body(page).first(where: { !before.contains($0) }) { return first }
        }
        return own.prefix(2).joined(separator: "/")
    }

    /// 머리말이나 꼬리말 한 장
    @MainActor
    private final class RunningTab {
        /// 확인이 할 일
        enum Plan {
            /// 커서의 문단에 새로 단다.
            case make
            /// 글만 든 것의 글을 바꾼다.
            case change(RunningText)
            /// 그림이나 표나 여러 모양이 든 것은 여기서 글을 바꾸면 잃는다. 본문에서 두 번 누른 것처럼 그 안으로 들어간다.
            case enter(RunningText)
        }

        let kind: RepeatedText.Kind
        private let name: String
        private let command: EngineName
        /// 이 쪽에 쓰이는 것, 그리고 이 문단에 달렸지만 보이지 않는 것
        var known: [RunningText] = []
        /// 칸에 채운 글이 어느 쪽들의 것인가
        private var filled = ""

        init(kind: RepeatedText.Kind, _ name: String, _ command: EngineName) { (self.kind, self.name, self.command) = (kind, name, command) }

        private var pages: String { "\(kind.rawValue).pages" }
        private var alignment: String { "\(kind.rawValue).alignment" }
        private var text: String { "\(kind.rawValue).text" }

        private func own(_ pages: String) -> RunningText? { known.first { $0.pages == pages } }
        func existing(_ model: FormModel) -> RunningText? { own(model.scope(.local).string(pages)) }

        func plan(_ model: FormModel) -> Plan { existing(model).map { $0.text == nil ? .enter($0) : .change($0) } ?? .make }

        var usual: [(String, JSONValue)] {
            filled = known.first?.pages ?? "every"
            return [(pages, .string(filled)), (alignment, .string(Self.alignment(of: own(filled)))), (text, .string(own(filled)?.text ?? ""))]
        }

        private static func alignment(of own: RunningText?) -> String { own.map { $0.alignment ?? "" } ?? "left" }

        /// '놓일 쪽'을 바꾸면 거기 있는 것의 글로 칸을 다시 채운다. 다른 쪽의 글이 남아 있으면 그 글로 덮게 된다. 사람이 고친 칸은 둔다.
        private func refill(_ scope: FormScope) {
            let now = scope.string(pages)
            guard now != filled else { return }
            let (old, new) = (own(filled), own(now))
            filled = now
            if scope.string(text) == old?.text ?? "" { scope.set(text, .string(new?.text ?? "")) }
            if scope.string(alignment) == Self.alignment(of: old) { scope.set(alignment, .string(Self.alignment(of: new))) }
        }

        /// 보낼 명령. 손댄 것이 없으면 `nil`이라 문서도 그대로다.
        func step(_ model: FormModel, at here: String, isCurrent: Bool) -> EngineCall.Step? {
            let scope = model.scope(.local)
            var params: [String: JSONValue] = ["pages": .string(scope.string(pages)), "text": .string(scope.string(text))]
            let aligned = scope.string(alignment)
            switch plan(model) {
            case .enter: return nil
            case .make:
                guard isCurrent || !scope.string(text).isEmpty else { return nil }
                params["at"] = .string(here)
                if !aligned.isEmpty { params["alignment"] = .string(aligned) }
            case .change(let known):
                let isAligned = aligned == Self.alignment(of: known)
                if isAligned, scope.string(text) == known.text { return nil }
                if !isAligned { params["alignment"] = .string(aligned) }
                params["at"] = .string(known.object.split(separator: "/").dropLast().joined(separator: "/"))
            }
            return (command, params)
        }

        var spec: DialogSpec.Tab {
            let isWritable: Field.Condition = { [unowned self] in if case .enter = plan($0.model) { false } else { true } }
            return .init(name, .local, [
                .init(nil, [
                    [.choice(pages, "놓일 쪽", [("every", "모든 쪽"), ("odd", "홀수 쪽"), ("even", "짝수 쪽")]), .icons(alignment, "정렬", [("left", "왼쪽", .symbol("text.alignleft")), ("center", "가운데", .symbol("text.aligncenter")), ("right", "오른쪽", .symbol("text.alignright"))], if: isWritable)],
                    [.fact("지금 있는 것") { [unowned self] in describe(existing($0)) }],
                    [.text(text, "글", placeholder: "비워 두면 빈칸으로 시작합니다", if: isWritable).showing([("{pages}", "‹전체 쪽수›"), ("{page}", "‹쪽 번호›")])],
                ]),
                .init(nil, [[.custom { [self] scope in
                    scope.model.watch { self.refill(scope) }
                    return Dialogs.headerParts(scope, text, isWritable)
                }], [.custom { [self] scope in
                    let note = Label("", Typeface.label, Palette.secondaryText, wraps: true)
                    note.preferredMaxLayoutWidth = 440
                    scope.model.watch { note.stringValue = isWritable(scope) ? "‹쪽 번호›는 그 쪽의 번호로, ‹전체 쪽수›는 전체 쪽수로 바뀝니다. 만들고 나면 커서가 그 안으로 들어가 이어 고칠 수 있습니다." : "그림이나 표, 여러 모양이 들어 있어 여기서는 글을 바꾸지 않습니다. 들어가서 고치면 모두 그대로 남습니다." }
                    return note
                }]]),
            ])
        }

        private func describe(_ own: RunningText?) -> String {
            guard let own else { return "없음" }
            return own.shown ? "\(own.fromPage)쪽부터 보입니다" : "\(own.fromPage)쪽의 문단에 달려 있고, 이 쪽에는 보이지 않습니다"
        }
    }

    /// 자주 넣는 것을 글 뒤에 붙인다.
    private static func headerParts(_ scope: FormScope, _ key: String, _ isWritable: @escaping Field.Condition) -> NSView {
        let day = Date().formatted(.dateTime.year().month().day().locale(Locale(identifier: "ko_KR")))
        let buttons = [("쪽 번호", "{page}"), ("쪽 번호 / 전체", "{page} / {pages}"), ("오늘 날짜", day)].map { title, text in
            PushButton(title) { scope.set(key, .string([scope.string(key), text].filter { !$0.isEmpty }.joined(separator: " "))) }
        }
        scope.model.watch { buttons.forEach { $0.isEnabled = isWritable(scope) } }
        return row(buttons)
    }

    /// 긴 문단이 쪽을 모두 차지했다. 앞쪽에서 이어진 문단에 달면 앞쪽부터 바뀐다.
    private static let nowhere = "이 쪽에서 시작하는 문단이 없어 이 쪽에만 할 수 없습니다. 쪽의 첫머리에서 Return을 눌러 문단을 나눈 뒤에 다시 해 주세요."

    /// 자리가 '없음'이면 모양을 바꿔도 보일 곳이 없다.
    private static let isPlaced: Field.Condition = { $0["place"] != nil && $0["place"] != "none" }

    static func pageNumber(canRestart: Bool) -> DialogSpec { DialogSpec(
        title: "쪽 번호", width: 420,
        tabs: [.init("", .pageNumber, [
            .init("자리", [[.custom(numberPlace)]]),
            .init("모양", [[.choice("number", "번호", numberFormats, if: isPlaced), .check("dash", "양옆에 줄표 넣기", if: isPlaced)], canRestart ? [.restart("number", "이 쪽의 번호").from(.numberRestart)] : [.note(nowhere)]]),
        ])],
        steps: { model in
            // 한 쪽에 새 번호가 여럿이면 모두 없애야 앞에서 이어진다.
            let every = model.given(.engine(.numberRestart)).details?["every"]?.array ?? []
            return model.steps.flatMap { step in
                step.0 == .numberRestart && step.1["number"] == "none" && !every.isEmpty ? every.map { at in (step.0, step.1.merging(["at": at]) { $1 }) } : [step]
            }
        }
    ) }

    /// 종이의 어디에 번호가 놓일지를 그림으로 고른다.
    private static func numberPlace(_ scope: FormScope) -> NSView {
        let places: [(edge: String, align: String, name: String)] = [
            ("top", "start", "왼쪽 위"), ("top", "center", "가운데 위"), ("top", "end", "오른쪽 위"), ("top", "outside", "바깥쪽 위"), ("none", "", "없음"),
            ("bottom", "start", "왼쪽 아래"), ("bottom", "center", "가운데 아래"), ("bottom", "end", "오른쪽 아래"), ("bottom", "outside", "바깥쪽 아래"), ("bottom", "inside", "안쪽 아래"),
        ]
        let grid = PickGrid("쪽 번호의 자리", columns: 5, cell: CGSize(width: 72, height: 80), places.map { edge, align, name in
            PickGrid.Option(value: "\(edge)-\(align)", name: name) { rect, color in
                let isPair = align == "outside" || align == "inside"
                let width: CGFloat = isPair ? 25 : 34
                let sheets = isPair ? [CGRect(x: rect.midX - width - 1, y: rect.minY + 9, width: width, height: 44), CGRect(x: rect.midX + 1, y: rect.minY + 9, width: width, height: 44)] : [CGRect(x: rect.midX - width / 2, y: rect.minY + 9, width: width, height: 44)]
                for (index, sheet) in sheets.enumerated() {
                    NSColor.white.setFill(); sheet.fill()
                    Palette.fieldBorder.setStroke(); NSBezierPath(rect: sheet.insetBy(dx: 0.5, dy: 0.5)).stroke()
                    guard edge != "none" else { continue }
                    let atLeft = align == "start" || (align == "outside" && index == 0) || (align == "inside" && index == 1)
                    let x = align == "center" ? sheet.midX - 3 : atLeft ? sheet.minX + 4 : sheet.maxX - 10
                    Palette.accent.setFill()
                    NSBezierPath(roundedRect: CGRect(x: x, y: edge == "top" ? sheet.minY + 4 : sheet.maxY - 8, width: 6, height: 4), xRadius: 1, yRadius: 1).fill()
                }
                let label = NSAttributedString(string: name, attributes: [.font: Typeface.caption, .foregroundColor: color])
                label.draw(at: NSPoint(x: rect.midX - label.size().width / 2, y: rect.maxY - 21))
            }
        }) { value in
            let parts = value.split(separator: "-").map(String.init)
            scope.set("place", parts.count == 2 ? ["edge": .string(parts[0]), "align": .string(parts[1])] : "none")
        }
        scope.model.watch { [weak grid] in grid?.show(scope["place"] == "none" ? "none-" : "\(scope.string("place.edge"))-\(scope.string("place.align"))") }
        return grid
    }

    static func hide(canHide: Bool) -> DialogSpec {
        let isOpen: Field.Condition = { _ in canHide }
        return DialogSpec(
            title: "감추기", width: 340,
            tabs: [.init("", .pageHide, [
                .init("이 쪽에서만 감출 것", [
                    [.check("header", "머리말", if: isOpen), .check("footer", "꼬리말", if: isOpen), .check("page_number", "쪽 번호", if: isOpen)],
                    [.check("master_page", "바탕쪽", if: isOpen), .check("border", "테두리", if: isOpen), .check("background", "배경", if: isOpen)],
                ]),
                .init(nil, [[.note(canHide ? "모두 끄고 확인하면 이 쪽의 감추기를 없앱니다." : nowhere)]]),
            ])]
        )
    }

    static let noteShape = DialogSpec(title: "각주·미주 모양", width: 470, tabs: [
        noteTab("각주", .footnotes, [("each_column", "단마다 아래"), ("across_columns", "쪽 전체 폭으로"), ("rightmost_column", "맨 오른쪽 단에")]),
        noteTab("미주", .endnotes, [("document_end", "문서의 끝"), ("section_end", "구역의 끝")]),
    ])

    private static func noteTab(_ title: String, _ source: FormSource, _ places: [(String, String)]) -> DialogSpec.Tab {
        let restarts = [("continuous", "앞 구역에 이어서"), ("each_section", "구역마다 새로")] + (source == .footnotes ? [("each_page", "쪽마다 새로")] : [])
        return .init(title, source, [
            .init("번호", [
                [.choice("set.number", "모양", numberFormats), .choice("set.restart", "매기기", restarts)],
                [.text("set.prefix", "앞 글자", isOptional: true, width: 64), .text("set.suffix", "뒤 글자", isOptional: true, width: 64)],
                [.number("set.start", "시작 번호", .count, 1...65535, if: { $0.string("set.restart") == "each_section" }), .check("set.superscript", "주석의 번호를 위 첨자로")],
            ]),
            .init("구분선", [[.line("set.line", "종류"), .lineWidth("set.line", "굵기")], [.color("set.line.color", "색", if: { $0.isOn("set.line") }), .custom(lineLength)]]),
            .init("간격과 자리", [
                [.length("set.above_line", "구분선 위", .millimeter, 0...100, step: 0.5), .length("set.below_line", "구분선 아래", .millimeter, 0...100, step: 0.5)],
                [.length("set.between_notes", "주석 사이", .millimeter, 0...100, step: 0.5), .choice("set.place", "놓을 곳", places)],
                [.check("set.beneath_text", "글 바로 아래에 이어 놓기")],
            ]),
        ])
    }

    /// 구분선의 길이는 단에 대한 비율이거나 정한 길이다.
    private static func lineLength(_ scope: FormScope) -> NSView {
        let length = scope.numberField("구분선 길이", unit: .millimeter, range: 0...500, step: 5, width: 84) { scope.set("set.line_length", ["length": .millimeters($0)]) }
        let kind = ChoiceField("구분선 길이", [.init("third_of_column", "단의 1/3"), .init("column", "단 전체"), .init("length", "정한 길이")]) {
            scope.set("set.line_length", $0 == "length" ? ["length": "50mm"] : .string($0))
        }
        scope.model.watch {
            let own = scope["set.line_length"]
            kind.show(own?.string ?? (own == nil ? nil : "length"))
            length.show(own?["length"]?.length(in: .millimeter))
            let isOn = scope.isOn("set.line")
            (kind.isEnabled, length.isEnabled) = (isOn, isOn && own?.object != nil)
        }
        return row([Label("길이", Typeface.body, Palette.secondaryText), kind, length])
    }
}
