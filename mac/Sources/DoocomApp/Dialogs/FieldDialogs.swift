import DesignSystem
import DoocomKit

/// 필드. 엔진에 아직 없어 메뉴에서 꺼져 있다. 인자의 이름은 엔진 작업자의 설계(누름틀 `guide`·`memo`·`name`·`form_editable`, 하이퍼링크 `kind`·`target`·`tip`, 책갈피 `name`)를 따랐다.
extension Dialogs {
    static let clickHere = DialogSpec(
        title: "누름틀", width: 420,
        tabs: [.init("", .fieldClickHere, [
            .init(nil, [[.text("guide", "안내문")], [.text("memo", "메모", placeholder: "채울 사람에게 보일 도움말")], [.text("name", "필드 이름", placeholder: "이름으로 채울 때 씁니다")]]),
            .init(nil, [[.check("form_editable", "양식 모드에서 고칠 수 있게")]]),
        ])],
        confirm: "넣기", usual: [.engine(.fieldClickHere): ["guide": "이곳을 누르고 내용을 넣으세요", "form_editable": true]]
    )

    static let bookmark = DialogSpec(
        title: "책갈피", width: 380,
        tabs: [.init("", .fieldBookmark, [.init(nil, [[.text("name", "이름", placeholder: "예: 추진 일정")]]), .init(nil, [[.note("커서가 있는 곳에 이름을 붙입니다. 하이퍼링크에서 이 이름으로 갈 수 있습니다.")]])])],
        confirm: "넣기"
    )

    static let hyperlink = DialogSpec(
        title: "하이퍼링크", width: 440,
        tabs: [.init("", .fieldHyperlink, [.init(nil, [
            [.choice("kind", "연결할 곳", [("web", "웹 주소"), ("mail", "전자 우편"), ("bookmark", "이 문서의 책갈피"), ("file", "다른 문서")])],
            [.text("target", "주소", placeholder: "https://")], [.text("tip", "설명", placeholder: "마우스를 올리면 보일 말")],
        ])])],
        confirm: "연결", usual: [.engine(.fieldHyperlink): ["kind": "web"]]
    )
}
