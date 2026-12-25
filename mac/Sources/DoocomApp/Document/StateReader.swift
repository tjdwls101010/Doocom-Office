import DoocomKit

extension DocumentState {
    /// 엔진의 등록소에서 온 것. 실행하는 동안 바뀌지 않는다.
    private static let known = Set(EngineCommand.registered.compactMap { EngineName(rawValue: $0.id) })

    /// 엔진에게 물어 지금 상태를 만든다.
    @MainActor
    init(reading session: EngineSession, view: ViewOptions, width: Double, zoom: Double, spelling: Bool = true, isTrying: Bool = false) {
        self.init()
        // 배치가 실패해 상태를 모르면, 고친 것과 되돌리기는 막지 않는다.
        engine = session.state ?? EngineState(modified: session.isModified, canUndo: true)
        engineCommands = Self.known
        place = session.place ?? Place()
        context = session.context ?? SelectionContext()
        field = session.field
        if let own = session.formats { (char, para, style, list) = (own.char, own.para, own.style, own.list) }
        styles = session.styles
        paper = session.paper(ofPage: max(0, engine.page - 1))
        self.view = view
        panels = PanelRule.visible(view, width: width)
        (self.zoom, self.spelling, self.isTrying) = (zoom, spelling, isTrying)
    }
}
