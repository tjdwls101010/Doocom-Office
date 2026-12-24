import DesignSystem
import DoocomKit

extension Dialogs {
    /// 암호는 전용 함수로 건다. 명령의 기록에 암호가 남지 않게 하려는 것이라, `.information`은 칸의 값을 담아 둘 자리일 뿐이다.
    static let password = DialogSpec(
        title: "문서 암호", width: 380,
        tabs: [.init("", .information, [
            .init(nil, [[Field(key: "password", label: "새 암호", kind: .secret)], [Field(key: "again", label: "한 번 더", kind: .secret)]]),
            .init(nil, [[.note("영문자, 숫자, 기호로 만듭니다. 다음에 저장할 때부터 걸립니다. 암호를 잊으면 문서를 열 수 없습니다.")]]),
        ])],
        confirm: "암호 걸기",
        extras: [.init(title: "암호 풀기") { _, owner in
            try owner.session.setPassword(nil)
            owner.pageView.refresh(contentChanged: true)
            owner.say("저장하면 암호가 풀립니다")
            return true
        }],
        submit: .custom { model, owner in
            let own = model.scope(.information)
            guard own.string("password") == own.string("again") else { throw DialogProblem("두 번 넣은 암호가 서로 다릅니다") }
            try owner.session.setPassword(own.string("password"))
            owner.pageView.refresh(contentChanged: true)
            owner.say("저장하면 암호가 걸립니다")
        }
    )

    static let information = DialogSpec(
        title: "문서 정보", width: 440,
        tabs: [
            .init("통계", .information, [
                .init("분량", [
                    [.fact("쪽") { "\($0.state.engine.pages.formatted())쪽" }], [.fact("글자(빈칸 포함)") { "\($0.state.engine.characters.formatted())자" }],
                    [.fact("원고지(200자)") { "\(Int((Double($0.state.engine.characters) / 200).rounded(.up)).formatted())장" }], [.fact("문단") { number($0, "paragraphs") }], [.fact("구역") { number($0, "sections") }],
                ]),
                .init("파일", [[.fact("형식") { $0.scope(.information).string("format", "–").uppercased() }], [.fact("보호") { ["password": "암호", "distribution": "배포용(읽기만)"][$0.scope(.information).string("protection")] ?? "없음" }]]),
                .init("들어 있는 것", [[.fact("개체") { model in
                    let objects = model.scope(.information).values.values["objects"]?.object ?? [:]
                    return objects.isEmpty ? "없음" : objects.sorted { $0.key < $1.key }.map { "\($0.key) \(Int($0.value.number ?? 0))" }.joined(separator: ", ")
                }]]),
            ]),
            .init("설명", .information, [
                .init(nil, [[information("title", "제목")], [information("author", "지은이")], [information("subject", "주제")], [information("keywords", "찾을 말")], [information("comment", "덧붙임")]]),
            ]),
        ],
        submit: .engine(.document)
    )

    private static func number(_ model: FormModel, _ key: String) -> String { model.scope(.information).values.number(key).map { Int($0).formatted() + "개" } ?? "–" }

    private static func information(_ key: String, _ label: String) -> Field {
        var own = Field.text(key, label)
        own.enabled = { $0.model.state.engineCommands.contains(.information) }
        return own
    }
}
