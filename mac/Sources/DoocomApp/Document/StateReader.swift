import DoocomKit

extension DocumentState {
    /// 엔진의 등록소에서 온 것. 실행하는 동안 바뀌지 않는다.
    private static let known = Set(EngineCommand.registered.compactMap { EngineName(rawValue: $0.id) })

    /// 엔진에게 물어 지금 상태를 만든다. 엔진이 모르는 것은 비운다.
    @MainActor
    init(reading session: EngineSession, view: ViewOptions, width: Double, zoom: Double) {
        self.init()
        engine = session.state ?? EngineState()
        engineCommands = Self.known
        place = session.place ?? place
        context = session.context ?? SelectionContext()
        char = session.properties(of: EngineName.charShape.rawValue)
        para = session.properties(of: EngineName.paraShape.rawValue)
        style = session.properties(of: EngineName.styleApply.rawValue)?.string("name")
        styles = session.styles
        paper = session.paper(ofPage: max(0, engine.page - 1))
        self.view = view
        panels = PanelRule.visible(view, width: width)
        self.zoom = zoom
    }
}
