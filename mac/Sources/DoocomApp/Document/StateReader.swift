import DoocomKit

extension DocumentState {
    /// 엔진의 등록소에서 온 것. 실행하는 동안 바뀌지 않는다.
    private static let known = Set(EngineCommand.registered.compactMap { EngineName(rawValue: $0.id) })

    /// 엔진에게 물어 지금 상태를 만든다.
    @MainActor
    init(reading session: EngineSession, view: ViewOptions, width: Double, zoom: Double, fit: PageView.Fit = .none, spelling: Bool = true, trying: String? = nil, missingFonts: [MissingFont] = [], grid: PageGrid? = nil) {
        self.init()
        // 배치가 실패해 상태를 모르면, 고친 것과 되돌리기는 막지 않는다.
        engine = session.state ?? EngineState(modified: session.isModified, canUndo: true)
        engineCommands = Self.known
        place = session.place ?? Place()
        context = session.context ?? SelectionContext()
        // 모든 쪽 보기에서는 고른 글이 보이지 않는다.
        if [.text, .cells].contains(context.selected.kind), !view.allPages { picked = session.selectionCount }
        field = session.field
        if context.isObjectPicked, let own = context.object { picture = session.picture(in: own.object) }
        if let own = session.formats { (char, para, style, list) = (own.char, own.para, own.style, own.list) }
        styles = session.styles
        paper = session.paper(ofPage: max(0, engine.page - 1))
        column = session.column
        self.view = view
        panels = PanelRule.visible(view, width: width)
        self.fit = fit
        (self.zoom, self.spelling, self.trying, self.missingFonts) = (zoom, spelling, trying, missingFonts)
        page = engine.page
        if let grid { (self.zoom, zoomRange, self.fit, page) = (grid.shownZoom, grid.zoomRange, .none, grid.selected + 1) }
        guard panels.inspector else { return }
        let ofTable: [EngineName] = context.table == nil ? [] : [.tableFormat, .cellFormat, .tableResizeColumns, .tableResizeRows]
        for name in [.pageSetup] + ofTable { details[name] = try? session.properties(of: name.rawValue) }
        // 같게 나눈 칸도 반올림 때문에 너비가 조금씩 달라, 엔진은 하나로 답하지 않는다.
        if !ofTable.isEmpty, details[.tableResizeColumns] == nil, let width = Self.evenColumnWidth(session, context) { details[.tableResizeColumns] = Properties(["width": width]) }
    }

    /// 고른 칸들의 너비가 0.05pt 안에서 같으면 그 너비
    @MainActor
    static func evenColumnWidth(_ session: EngineSession, _ context: SelectionContext) -> JSONValue? {
        guard let span = context.cells.flatMap(CellSpan.init), let table = session.geometry(ofPage: session.caret.page)?.tables.first(where: { $0.table == context.table }) else { return nil }
        let edges = table.columns.filter { (span.columns.lowerBound - 1...span.columns.upperBound).contains($0.number) }.map(\.at)
        let widths = zip(edges.dropFirst(), edges).map { $0 - $1 }
        guard let least = widths.min(), let most = widths.max(), most - least < 0.05 else { return nil }
        return .points(least)
    }
}
