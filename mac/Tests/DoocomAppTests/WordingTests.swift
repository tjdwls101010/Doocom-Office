import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 실패를 알리는 말. 엔진의 말은 CLI와 함께 쓰는 것이라, 화면에는 화면의 말로 보여야 한다.
@MainActor
struct WordingTests {
    @Test("숫자로 끝나는 버전에도 읽는 소리에 맞는 조사가 붙는다")
    func particles() {
        let by = (0...9).map { Wording.with("으로", "로", after: "0.4.\($0)") }
        #expect(by.map { String($0.dropFirst(5)) } == ["으로", "로", "로", "으로", "로", "로", "으로", "로", "로", "로"])
        #expect((0...9).map { String(Wording.with("을", "를", after: "\($0)").dropFirst()) } == ["을", "을", "를", "을", "를", "를", "을", "을", "을", "를"])
        #expect(Wording.with("으로", "로", after: "서울") == "서울로" && Wording.with("을", "를", after: "문서") == "문서를")
    }

    @Test("엔진의 말에서 주소와 명령의 이름과 인자의 예를 떼고 높임말로 보인다", arguments: [
        ("s1/p7/t1: 칸이 하나뿐이라 합칠 것이 없다. 둘 이상을 고른다", "칸이 하나뿐이라 합칠 것이 없습니다. 둘 이상을 고르세요"),
        ("2번째 명령 `table.resize`: s1/p7/t1/r2c1/p1@0: 칸이 작아 100개로 나눌 수 없다. 37개까지 나눌 수 있다", "칸이 작아 100개로 나눌 수 없습니다. 37개까지 나눌 수 있습니다"),
        ("인자가 틀렸다: 이름이 `본문`인 스타일이 이미 있다. 다른 이름을 쓰거나 `style.edit`로 고친다", "이름이 “본문”인 스타일이 이미 있습니다"),
        ("`abc`에 맞는 곳이 없다. 띄어쓰기와 `match_case`, `whole_word`, 모양 조건을 확인한다", "“abc”에 맞는 곳이 없습니다"),
        ("인자가 틀렸다: 길이가 너무 크다. `picture.crop`의 인자 예: {\"object\": \"s1/p5/o1\", \"left\": \"5pt\"}", "길이가 너무 큽니다"),
        ("인자가 틀렸다: 정규식을 읽지 못했다: regex parse error:\n    (\n    ^\nerror: unclosed group", "정규식이 맞지 않습니다"),
        ("한글 문서(hwp, hwpx)가 아니다", "한글 문서(hwp, hwpx)가 아닙니다"), ("암호가 걸린 문서다", "암호가 걸린 문서입니다"), ("이 문서는 3쪽까지다", "이 문서는 3쪽까지입니다"),
        ("파일을 읽지 못했다: 보고한다.hwp", "파일을 읽지 못했습니다: 보고한다.hwp"), ("덮어쓰지 않았다", "덮어쓰지 않았습니다"), ("배포용 문서는 PDF로 내보내지 않는다", "배포용 문서는 PDF로 내보내지 않습니다"),
        ("이미 화면의 말입니다. 그대로 두세요", "이미 화면의 말입니다. 그대로 두세요"),
        // 남의 글(백틱 안)은 한 글자도 바뀌지 않고, 까닭이 사라지지 않는다.
        ("`정규식을 읽지 못했다`에 맞는 곳이 없다. 띄어쓰기와 `match_case`, `whole_word`, 모양 조건을 확인한다", "“정규식을 읽지 못했다”에 맞는 곳이 없습니다"),
        ("`` a. `b` ``에 맞는 곳이 없다. 띄어쓰기와 `match_case`를 확인한다", "“a. `b`”에 맞는 곳이 없습니다"),
        ("인자가 틀렸다: 이름이 `한다: 1. 한다`인 스타일이 이미 있다. 다른 이름을 쓰거나 `style.edit`로 고친다", "이름이 “한다: 1. 한다”인 스타일이 이미 있습니다"),
        ("인자가 틀렸다: 이름이 ``foo`bar``인 스타일이 이미 있다. 다른 이름을 쓰거나 `style.edit`로 고친다", "이름이 “foo`bar”인 스타일이 이미 있습니다"),
        ("`/Users/me/보고한다. 최종: s1/p3.hwp`은 읽기 전용이다. 다른 이름으로 저장하거나 Finder의 정보 창에서 권한을 바꾼다", "“/Users/me/보고한다. 최종: s1/p3.hwp”은 읽기 전용입니다. 다른 이름으로 저장하거나 Finder의 정보 창에서 권한을 바꾸세요"),
        ("이름이 `x`인 책갈피가 없다. 있는 책갈피: `name`, `a.b`", "이름이 “x”인 책갈피가 없습니다. 있는 책갈피: “name”, “a.b”"),
        // 문장의 끝
        ("그리지 못했다: 종이의 크기가 이상하다", "그리지 못했습니다: 종이의 크기가 이상합니다"),
        ("저장할 내용을 다시 읽어 보니 문서와 달라 멈췄다. 원본은 그대로다: 파일이 손상됐다: 문단이 잘렸다", "저장할 내용을 다시 읽어 보니 문서와 달라 멈췄습니다. 원본은 그대로입니다: 파일이 손상됐습니다: 문단이 잘렸습니다"),
        ("형식은 hwpx나 hwp다", "형식은 hwpx나 hwp입니다"), ("한 번에 100개 이하다", "한 번에 100개 이하입니다"), ("칸이 모자라다", "칸이 모자랍니다"), ("PNG, JPEG 그림이 아니다", "PNG, JPEG 그림이 아닙니다"),
        // 할 일이면 시키고, 사실이면 시키지 않는다.
        ("그림이나 도형이 아니라 크기를 바꿀 수 없다. 수식의 크기는 글자 크기가 정한다", "그림이나 도형이 아니라 크기를 바꿀 수 없습니다. 수식의 크기는 글자 크기가 정합니다"),
        ("여백을 빼면 본문이 너무 작다. 본문은 가로세로 28.35pt 이상이어야 한다", "여백을 빼면 본문이 너무 작습니다. 본문은 가로세로 28.35pt 이상이어야 합니다"),
        ("배포용 문서라 읽고 그릴 수만 있다. 고치거나 다른 형식으로 바꾸지 못한다", "배포용 문서라 읽고 그릴 수만 있습니다. 고치거나 다른 형식으로 바꾸지 못합니다"),
        ("하이퍼링크는 문단을 넘을 수 없다. 문단마다 따로 건다", "하이퍼링크는 문단을 넘을 수 없습니다. 문단마다 따로 거세요"), ("여는 동안 파일이 바뀌었다. 다시 한다", "여는 동안 파일이 바뀌었습니다. 다시 하세요"),
        ("묶은 개체이거나 크기가 깨져 있어 돌릴 수 없다. 묶음을 풀고 하나씩 돌린다", "묶은 개체이거나 크기가 깨져 있어 돌릴 수 없습니다. 묶음을 풀고 하나씩 돌리세요"),
        // 주소
        ("s1/p3/t1/r2c1/p1@4: 지울 범위에 표나 그림 같은 개체가 있다. 함께 지우려면 `objects`를 true로 주고, 남기려면 개체의 앞과 뒤를 따로 지운다", "지울 범위에 표나 그림 같은 개체가 있습니다"),
        ("범위의 처음이 끝보다 뒤에 있다(처음 s1/p3, 끝 s1/p1)", "범위의 처음이 끝보다 뒤에 있습니다"), ("한 표의 칸이 아니라 함께 고를 수 없다(s1/p1, s1/p2). 따로 한다", "한 표의 칸이 아니라 함께 고를 수 없습니다. 따로 하세요"),
        // 인자의 꼴이 틀렸다는 말은 라이브러리가 영어로 한다.
        ("인자가 틀렸다: invalid value: string \"두 글자\", expected a character. `list.bullet`의 인자 예: {\"from\": \"s1/p2\"}", "넣은 값을 쓸 수 없습니다"),
    ])
    func plain(engine: String, shown: String) { #expect(EngineError(reason: engine).localizedDescription == shown) }

    @Test("대화상자의 빈 칸과 틀린 값은 그 칸의 이름으로 말한다", arguments: [
        (DialogID.numbering, "다른 글머리표", "두 글자", "글머리표는 한 글자로 넣어 주세요"), (.bookmark, "이름", " ", "책갈피의 이름을 넣어 주세요"), (.hyperlink, "주소", "", "연결할 주소를 넣어 주세요"),
        (.password, "새 암호", "", "새 암호를 넣어 주세요"),
    ])
    func fields(id: DialogID, field: String, typed: String, said: String) throws {
        let bench = try Bench.report()
        bench.window.present(id)
        let dialog = try #require(bench.window.dialog)
        try Hand(view: dialog.view).set(field, typed)
        dialog.confirm()
        #expect(bench.window.dialog != nil)
        #expect(dialog.view.descendants(NSTextField.self).filter { !$0.isHidden && $0.textColor == Palette.danger }.map(\.stringValue) == [said])
    }

    @Test("책갈피가 없는 문서에서 책갈피로 연결하려 하면 만들라고 말한다")
    func noBookmarks() throws {
        let bench = try Bench.report()
        bench.window.present(.hyperlink)
        let dialog = try #require(bench.window.dialog)
        try Hand(view: dialog.view).set("연결할 곳", "이 문서의 책갈피")
        dialog.confirm()
        #expect(dialog.view.descendants(NSTextField.self).contains { !$0.isHidden && $0.textColor == Palette.danger && $0.stringValue == "연결할 책갈피가 없습니다. 먼저 입력 메뉴에서 책갈피를 넣어 주세요" })
    }
}
