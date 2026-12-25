import DesignSystem
import DoocomKit
import Foundation

/// 누름틀, 책갈피, 하이퍼링크. 넣는 것과 고치는 것이 같은 칸을 쓰고, 고칠 때의 값은 `field.format`의 `set` 안에 있다.
extension Dialogs {
    static let clickHere = DialogSpec(
        title: "누름틀", width: 420, tabs: [clickHereTab(.fieldClickHere)], confirm: "넣기", usual: [.engine(.fieldClickHere): ["guide": "이곳을 누르고 내용을 넣으세요", "form_editable": true]]
    )
    static let editClickHere = DialogSpec(title: "누름틀 고치기", width: 420, tabs: [clickHereTab(.fieldFormat, "set.")])

    private static func clickHereTab(_ command: EngineName, _ prefix: String = "") -> DialogSpec.Tab {
        .init("", command, [
            .init(nil, [
                [.text(prefix + "guide", "안내문")], [.text(prefix + "memo", "메모", placeholder: "채울 사람에게 보일 도움말")], [.text(prefix + "name", "필드 이름", placeholder: "이름으로 채울 때 씁니다")],
            ]),
            .init(nil, [[.check(prefix + "form_editable", "양식 모드에서 고칠 수 있게")]]),
        ])
    }

    static func bookmark(_ state: DocumentState) -> DialogSpec {
        let wraps = state.context.selected.kind == .text
        return DialogSpec(
            title: "책갈피", width: 380,
            tabs: [.init("", .fieldBookmark, [
                .init(nil, [[.text("name", "이름", placeholder: "예: 추진 일정")]]),
                .init(nil, [[.note((wraps ? "고른 글에" : "커서가 있는 곳에") + " 이름을 붙입니다. 하이퍼링크와 찾아가기에서 이 이름으로 갈 수 있습니다.")]]),
            ])],
            confirm: "넣기",
            steps: { model in
                var params: [String: JSONValue] = ["name": .string(try bookmarkName(model.scope(.engine(.fieldBookmark)).string("name")))]
                if wraps { (params["at"], params["to"]) = (.string(state.place.from), .string(state.place.to)) }
                return [(.fieldBookmark, params)]
            }
        )
    }
    static let editBookmark = DialogSpec(
        title: "책갈피 이름 바꾸기", width: 380,
        tabs: [.init("", .fieldFormat, [.init(nil, [[.text("set.name", "이름")]]), .init(nil, [[.note("이 책갈피로 가던 하이퍼링크는 따라 바뀌지 않습니다.")]])])],
        steps: { model in
            _ = try bookmarkName(model.scope(.engine(.fieldFormat)).string("set.name"))
            return model.steps
        }
    )

    private static func bookmarkName(_ text: String) throws -> String {
        guard !text.trimmingCharacters(in: .whitespaces).isEmpty else { throw DialogProblem("책갈피의 이름을 넣어 주세요") }
        return text
    }

    static func hyperlink(_ state: DocumentState, bookmarks: [String]) -> DialogSpec {
        // 고른 글이 있으면 그 글에 건다.
        let text: [[Field]] = state.hasSelection ? [] : [[.text("text", "보일 글", placeholder: "비워 두면 주소를 보입니다")]]
        return DialogSpec(
            title: "하이퍼링크", width: 440,
            tabs: [.init("", .fieldHyperlink, [.init(nil, linkRows("", bookmarks) + text)])],
            confirm: "연결",
            steps: { model in
                let own = model.scope(.engine(.fieldHyperlink))
                var params = try linkParams(own, "", bookmarks)
                if !own.string("text").isEmpty { params["text"] = own["text"] }
                return [(.fieldHyperlink, params)]
            },
            usual: [.engine(.fieldHyperlink): ["kind": "web"]]
        )
    }

    static func editHyperlink(_ state: DocumentState, bookmarks: [String]) -> DialogSpec {
        // 그림에 건 링크에는 글이 없다.
        let text: [[Field]] = state.field?.text.isEmpty == false ? [[Field.text("text", "보일 글").from(.fieldFill)]] : []
        return DialogSpec(
            title: "링크 고치기", width: 440,
            tabs: [.init("", .fieldFormat, [.init(nil, linkRows("set.", bookmarks) + text)])],
            steps: { model in
                var steps: [EngineCall.Step] = []
                // 갈래가 바뀌면 주소의 뜻도 바뀌어 엔진은 둘을 함께 받는다.
                if var params = model.arguments(.engine(.fieldFormat)) {
                    params["set"] = .object(try linkParams(model.scope(.engine(.fieldFormat)), "set.", bookmarks))
                    steps.append((.fieldFormat, params))
                }
                if let params = model.arguments(.engine(.fieldFill)) { steps.append((.fieldFill, params)) }
                return steps
            }
        )
    }

    private static func linkRows(_ prefix: String, _ bookmarks: [String]) -> [[Field]] {
        let isInside: Field.Condition = { $0.string(prefix + "kind") == "bookmark" }
        return [
            [.choice(prefix + "kind", "연결할 곳", [("web", "웹 주소"), ("mail", "전자 우편"), ("bookmark", "이 문서의 책갈피"), ("file", "다른 문서")])],
            [.text(prefix + "target", "주소", placeholder: "예: www.example.com (https://는 저절로 붙습니다)", if: { !isInside($0) })],
            [.choice(prefix + "target", "책갈피", bookmarks.isEmpty ? [("", "책갈피가 없습니다")] : bookmarks.map { ($0, $0) }, if: { isInside($0) && !bookmarks.isEmpty })],
        ]
    }

    private static func linkParams(_ scope: FormScope, _ prefix: String, _ bookmarks: [String]) throws -> [String: JSONValue] {
        let kind = scope.string(prefix + "kind")
        let target = scope.string(prefix + "target")
        // 두 칸이 같은 값을 쓰므로, 웹 주소를 쓰다가 갈래를 바꾸면 책갈피 칸은 비어 보이는데 주소가 남아 있다.
        if target.trimmingCharacters(in: .whitespaces).isEmpty || kind == "bookmark" && !bookmarks.contains(target) {
            throw DialogProblem(kind != "bookmark" ? "연결할 주소를 넣어 주세요" : bookmarks.isEmpty ? "연결할 책갈피가 없습니다. 먼저 입력 메뉴에서 책갈피를 넣어 주세요" : "연결할 책갈피를 골라 주세요")
        }
        return ["kind": .string(kind), "target": .string(LinkTarget.completed(scope.string(prefix + "target"), kind: kind))]
    }
}
