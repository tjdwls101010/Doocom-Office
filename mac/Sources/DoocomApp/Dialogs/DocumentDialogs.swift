import DesignSystem
import DoocomKit

extension EngineState.Lock {
    /// 상태줄에 늘 보이는 말. 알림은 다음 일에 지워진다.
    var told: String? {
        switch self {
        case .none: nil
        case .locked: "암호 문서"
        case .willLock: "저장하면 암호가 걸림"
        case .willUnlock: "저장하면 암호가 풀림"
        case .willChange: "저장하면 암호가 바뀜"
        }
    }
    /// 좁은 상태줄의 말. 아직 저장하지 않은 것까지 가린다.
    var short: String {
        switch self {
        case .none: ""
        case .locked: "암호"
        case .willLock: "암호 설정"
        case .willUnlock: "암호 해제"
        case .willChange: "암호 변경"
        }
    }
}

extension Dialogs {
    /// 풀 암호가 없는 문서에는 푸는 단추를 두지 않는다.
    static func password(isLocked: Bool) -> DialogSpec {
        var own = password
        if !isLocked { own.extras = [] }
        return own
    }

    /// 암호는 명령이 아니라 전용 함수로 건다. 명령의 기록에 암호가 남지 않게 하려는 것이다.
    private static let password = DialogSpec(
        title: "문서 암호", width: 380,
        tabs: [.init("", .local, [
            .init(nil, [[.fact("지금") { switch $0.state.engine.lock { case .none: "암호 없음"; case .locked: "암호가 걸려 있음"; case let other: other.told ?? "" } }]]),
            .init(nil, [[Field(path: "password", label: "새 암호", kind: .secret)], [Field(path: "again", label: "암호 확인", kind: .secret)]]),
            .init(nil, [[.note("영문자, 숫자, 기호를 사용하세요. 다음에 저장할 때부터 적용됩니다. 암호를 잊어버리면 문서를 열 수 없습니다.")]]),
        ])],
        confirm: "암호 걸기",
        extras: [.init(title: "암호 풀기") { _, owner in
            try owner.session.setPassword(nil)
            owner.pageView.refresh(contentChanged: true)
            owner.say("저장하면 암호가 풀립니다")
            return .closes
        }],
        act: { model, owner in
            let own = model.scope(.local)
            guard !own.string("password").isEmpty else { throw DialogProblem("새 암호를 입력하세요") }
            guard own.string("password") == own.string("again") else { throw DialogProblem("암호가 일치하지 않습니다") }
            try owner.session.setPassword(own.string("password"))
            owner.pageView.refresh(contentChanged: true)
            owner.say("저장하면 암호가 걸립니다")
        }
    )

    /// 통계와 파일의 사실은 화면이 열 때 `local`에 채운다.
    static func information(isLocked: Bool) -> DialogSpec { DialogSpec(
        title: "문서 정보", width: 440,
        tabs: [
            .init("통계", .local, [
                .init("분량", [
                    [count("쪽", "pages", "쪽")], [count("글자(공백 포함)", "characters", "자")], [count("글자(공백 제외)", "characters_without_spaces", "자")], [count("낱말", "words", "개")],
                    [.fact("원고지(200자)") { sheets(Int($0.scope(.local).number("characters"))) }], [count("문단", "paragraphs", "개")], [count("구역", "sections", "개")],
                ]),
                .init("파일", [[.fact("형식") { model in HancomDocument.formats.first { $0.key == model.scope(.local).string("format") }?.name ?? "" }], [.fact("보호") { ["password": "암호", "distribution": "배포용(읽기만)"][$0.scope(.local).string("protection")] ?? "없음" }]]),
                .init("포함된 개체", [[.fact("개체") { model in
                    let objects = model.scope(.local)["objects"]?.object ?? [:]
                    return objects.isEmpty ? "없음" : objects.sorted { $0.key < $1.key }.map { "\(objectNames[$0.key] ?? $0.key) \(Int($0.value.number ?? 0))" }.joined(separator: ", ")
                }]]),
            ]),
            .init("설명", .information, (isLocked ? [.init(nil, [[.note(Need.readOnly)]])] : []) + [.init(nil, [[.text("set.title", "제목")], [.text("set.author", "지은이")], [.text("set.subject", "주제")], [.text("set.keywords", "키워드")], [.text("set.comments", "기타")], [.text("set.date", "날짜")]])]),
        ]
    ) }

    /// 엔진이 개체의 종류를 부르는 말과 화면의 말
    nonisolated static let objectNames = [
        "table": "표", "picture": "그림", "text_box": "글상자", "line": "선", "rectangle": "사각형", "ellipse": "타원", "arc": "호", "polygon": "다각형", "curve": "곡선", "connector": "연결선",
        "group": "묶은 개체", "embedded": "차트·OLE", "equation": "수식", "note": "각주·미주", "header_footer": "머리말·꼬리말", "form": "양식 개체", "field": "필드", "bookmark": "책갈피", "unknown": "기타 개체",
    ]

    /// 200자 원고지의 매수. 빈칸도 한 칸을 차지한다.
    static func sheets(_ characters: Int) -> String { "\(((characters + 199) / 200).formatted())장" }

    private static func count(_ label: String, _ key: String, _ unit: String) -> Field { .fact(label) { Int($0.scope(.local).number(key)).formatted() + unit } }

    static func facts(_ session: EngineSession) -> [String: JSONValue] {
        var out: [String: JSONValue] = [:]
        if let own = session.statistics {
            for (key, value) in [("pages", own.pages), ("characters", own.characters), ("characters_without_spaces", own.charactersWithoutSpaces), ("words", own.words), ("paragraphs", own.everyParagraph), ("sections", own.sections)] { out[key] = .number(Double(value)) }
        }
        if let own = session.summary {
            (out["format"], out["protection"]) = (.string(own.format), own.protection.map(JSONValue.string))
            out["objects"] = .object(own.objects.mapValues { .number(Double($0)) })
        }
        return out
    }
}
