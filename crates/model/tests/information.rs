#![allow(clippy::unwrap_used)]

use doocom_model::information::Timestamp;

/// `date -u -r 초`로 얻은 값이다.
#[test]
fn 시각을_글로_적고_다시_읽는다() {
    for (seconds, text) in [
        (0, "1970-01-01T00:00:00Z"),
        (951_782_399, "2000-02-28T23:59:59Z"),
        (951_782_400, "2000-02-29T00:00:00Z"),
        (1_798_119_659, "2026-12-24T13:40:59Z"),
        (4_107_542_400, "2100-03-01T00:00:00Z"),
        (-2_203_891_200, "1900-03-01T00:00:00Z"),
        (-1, "1969-12-31T23:59:59Z"),
    ] {
        assert_eq!(Timestamp(seconds).to_string(), text);
        assert_eq!(text.parse::<Timestamp>().unwrap(), Timestamp(seconds));
    }
    for wrong in [
        "",
        "2026-12-24",
        "2026-13-01T00:00:00Z",
        "2026-1-2-3T00:00:00Z",
        "2026-01-01T24:00:00Z",
        "-1-01-01T00:00:00Z",
    ] {
        assert!(wrong.parse::<Timestamp>().is_err(), "{wrong}");
    }
}
