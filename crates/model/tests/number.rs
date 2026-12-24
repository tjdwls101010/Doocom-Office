use doocom_model::number::number_text;

/// 번호 꼴의 뜻은 형식 명세의 이름(`DIGIT`, `CIRCLED_DIGIT`, …)이다.
#[test]
fn 번호_꼴마다의_글() {
    let texts = |kind, numbers: &[u32]| {
        numbers
            .iter()
            .map(|n| number_text(kind, *n))
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(texts(0, &[1, 12]), "1 12");
    assert_eq!(texts(1, &[1, 10, 20, 21, 35, 36, 50, 51]), "① ⑩ ⑳ ㉑ ㉟ ㊱ ㊿ 51");
    assert_eq!(texts(2, &[1, 4, 9, 14, 40, 1999]), "I IV IX XIV XL MCMXCIX");
    assert_eq!(texts(3, &[8]), "viii");
    assert_eq!(texts(4, &[1, 26, 27, 52, 53]), "A Z AA AZ BA");
    assert_eq!(texts(5, &[2]), "b");
    assert_eq!(texts(6, &[1, 26]), "Ⓐ Ⓩ");
    assert_eq!(texts(7, &[1]), "ⓐ");
    assert_eq!(texts(8, &[1, 14, 15]), "가 하 거");
    assert_eq!(texts(9, &[1, 14, 15]), "㉮ ㉻ 15");
    assert_eq!(texts(10, &[1, 14]), "ㄱ ㅎ");
    assert_eq!(texts(11, &[1, 14]), "㉠ ㉭");
    assert_eq!(texts(12, &[1, 10, 11, 20, 105]), "일 십 십일 이십 백오");
    assert_eq!(texts(13, &[1, 23]), "一 二十三");
    assert_eq!(texts(14, &[1, 10]), "㊀ ㊉");
    assert_eq!(texts(15, &[1, 10]), "갑 계");
    assert_eq!(texts(16, &[1]), "甲");
    assert_eq!(texts(0x84, &[1, 12]), "01 12");
    // 0과 모르는 꼴은 숫자다.
    assert_eq!(texts(4, &[0]), "0");
    assert_eq!(texts(77, &[3]), "3");
}
