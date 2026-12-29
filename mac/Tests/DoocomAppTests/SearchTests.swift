import Testing

@testable import DoocomApp

/// ⌘K가 찾는 법
struct SearchTests {
    private func best(_ query: String) -> String? { CommandSearch.find(query, in: CommandTable.all).first?.command.title }

    @Test("글자마다 첫소리를 뽑는다")
    func initials() {
        #expect(Hangul.initials("자간 넓게") == "ㅈㄱ ㄴㄱ")
        #expect(Hangul.initials("표 A") == "ㅍ A")
    }

    @Test("초성으로 찾는다", arguments: [("ㅈㄱ", "자간"), ("ㅈㅍ", "장평"), ("ㄱㅈㅁㅇ", "글자 모양"), ("ㅍㅁㄷㄱ", "표 만들기"), ("ㅍㅈㅇㅈ", "편집 용지")])
    func byInitials(query: String, title: String) throws {
        #expect(try #require(best(query)).hasPrefix(title))
    }

    @Test("입력기가 자음 둘을 겹받침으로 합쳐도 초성으로 본다")
    func mergedConsonants() {
        #expect(Hangul.matches("ㄳ", in: "모든 기능 검색"))
        #expect(!Hangul.matches("ㄳ", in: "글꼴"))
    }

    @Test("치는 중인 마지막 글자도 맞춘다")
    func unfinishedSyllable() {
        #expect(Hangul.matches("자가", in: "자간"))
        #expect(Hangul.matches("자ㄱ", in: "자간"))
        #expect(!Hangul.matches("가자", in: "간자"), "가운데 글자는 다 친 것이다")
    }

    @Test("친 그대로 맞은 것이, 끝 글자를 치는 도중으로 읽어야 맞는 것보다 먼저다")
    func exactFirst() throws {
        let found = CommandSearch.find("글", in: CommandTable.all).map(\.command.title)
        let (exact, typing) = (try #require(found.firstIndex { $0.contains("글") }), try #require(found.firstIndex { $0.hasPrefix("그림") }))
        #expect(exact == 0 && exact < typing && found[..<typing].allSatisfy { $0.contains("글") || !$0.hasPrefix("그") }, "\(found.prefix(8))")
        for (query, text) in [("호", "회의"), ("횡", "회의"), ("갑", "가방"), ("삯", "삭세")] { #expect(Hangul.position(of: query, in: text, isTyping: true) == 0 && Hangul.position(of: query, in: text) == nil, "\(query)") }
        #expect(best("오") == CommandTable.all.first { $0.title.hasPrefix("오") }?.title || best("오")?.hasPrefix("오") == true)
    }

    @Test("영어와 한컴 용어로도 찾는다", arguments: [("bold", "진하게"), ("page setup", "편집 용지"), ("letter spacing", "자간"), ("모양복사", "모양 복사"), ("볼드", "진하게")])
    func byOtherNames(query: String, title: String) throws {
        #expect(try #require(best(query)).hasPrefix(title))
    }

    @Test("한컴과 다른 앱의 말로도 찾는다. 대화상자 안에만 있는 것은 그 대화상자를 답한다", arguments: [
        ("표 삽입", "표 만들기"), ("그림 삽입", "그림"), ("행 추가", "줄·칸 추가하기"), ("열 추가", "줄·칸 추가하기"), ("셀 병합", "셀 합치기"), ("셀 분할", "셀 나누기"), ("글자 크기", "글자 모양"),
        ("형광펜", "글자 모양"), ("음영", "글자 모양"), ("비밀번호", "문서 암호"), ("용지 방향", "편집 용지"), ("제목 줄 반복", "표·셀 속성"), ("실행 복귀", "다시 실행"),
        ("리퀴드", "설정"), ("외관", "설정"),
    ])
    func byWordsOfOthers(query: String, title: String) throws { #expect(CommandSearch.find(query, in: CommandTable.all).prefix(3).contains { $0.command.title.hasPrefix(title) }, "\(CommandSearch.find(query, in: CommandTable.all).prefix(4).map(\.command.title))") }

    @Test("스타일은 번호가 아니라 그 문서에서의 이름으로 보이고 찾힌다")
    @MainActor
    func stylesByName() throws {
        let state = try Bench.report().window.state
        let found = CommandSearch.find("개요 1", in: CommandTable.all) { $0.name(in: state) }
        let first = try #require(found.first).command
        #expect(first.id.name.hasPrefix("style.apply.") && first.name(in: state) == "개요 1", "\(found.prefix(3).map(\.command.title))")
        // 기능과 이름이 같은 스타일은 기능의 뒤다. Return이 말없이 문단의 모양을 바꾸면 안 된다.
        let same = CommandSearch.find("쪽 번호", in: CommandTable.all) { $0.id == "style.apply.10" ? "쪽 번호" : $0.name(in: state) }
        #expect(same.first?.command.id == "page.number" && same.contains { $0.command.id == "style.apply.10" })
    }

    @Test("없는 말이면 아무것도 주지 않는다")
    func nothing() { #expect(CommandSearch.find("꿰뚫", in: CommandTable.all).isEmpty) }
}
