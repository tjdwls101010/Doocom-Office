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

    @Test("영어와 한컴 용어로도 찾는다", arguments: [("bold", "진하게"), ("page setup", "편집 용지"), ("letter spacing", "자간"), ("모양복사", "모양 복사"), ("볼드", "진하게")])
    func byOtherNames(query: String, title: String) throws {
        #expect(try #require(best(query)).hasPrefix(title))
    }

    @Test("없는 말이면 아무것도 주지 않는다")
    func nothing() { #expect(CommandSearch.find("꿰뚫", in: CommandTable.all).isEmpty) }
}
