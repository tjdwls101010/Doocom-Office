use doocom_model::{
    position::{ParagraphPath, Position},
    step::{ListPlace, Moved, Side, Step, map_through},
};

fn body(index: usize, offset: usize) -> Position {
    Position {
        path: ParagraphPath::body(0, index),
        offset,
    }
}

/// 본문 2번 문단의 5번째 글자 자리에 놓인 표에서, 1번 칸의 3번 문단
fn in_cell(offset: usize) -> Position {
    Position {
        path: ParagraphPath::inside(&body(2, 5), 1, 3),
        offset,
    }
}

fn moved(step: Step, position: &Position) -> Moved {
    step.map(position, Side::After)
}

#[test]
fn 자리의_크기는_문서에_나오는_순서다() {
    let next_cell = Position {
        path: ParagraphPath::inside(&body(2, 5), 2, 0),
        offset: 0,
    };
    let nested = Position {
        path: ParagraphPath::inside(&in_cell(4), 0, 0),
        offset: 9,
    };
    let in_order = [
        body(1, 99),
        body(2, 5),
        in_cell(0),
        in_cell(4),
        nested,
        in_cell(5),
        next_cell,
        body(2, 6),
        body(3, 0),
    ];
    for pair in in_order.windows(2) {
        assert!(pair[0] < pair[1], "{pair:?}");
    }
    assert!(ParagraphPath::body(0, 9) < ParagraphPath::body(1, 0));
}

#[test]
fn 길은_컨트롤을_거쳐_안으로_들어가고_다시_나온다() {
    let path = in_cell(0).path;
    assert_eq!((path.section(), path.index(), path.is_body()), (0, 3, false));
    assert_eq!(path.owner(), Some((body(2, 5), 1)));
    assert_eq!(ParagraphPath::body(1, 4).owner(), None);
    assert!(path.same_list(&path.with_index(7)));
    assert!(!path.same_list(&ParagraphPath::inside(&body(2, 5), 0, 3)), "다른 칸");
    assert!(!path.same_list(&ParagraphPath::body(0, 3)), "본문");
}

#[test]
fn 표_앞의_글과_문단이_바뀌면_칸_안의_자리도_따라간다() {
    let path = ParagraphPath::body(0, 2);
    let at = |index, offset| {
        let owner = body(index, offset);
        Moved::To(Position {
            path: ParagraphPath::inside(&owner, 1, 3),
            offset: 4,
        })
    };
    let cell = in_cell(4);
    let text = |at, removed, inserted| Step::Text {
        path: path.clone(),
        at,
        removed,
        inserted,
    };
    assert_eq!(moved(text(0, 1, 3), &cell), at(2, 7));
    // 표 바로 앞에 넣은 글은 표를 민다. 바로 뒤에 넣은 글은 밀지 않는다.
    assert_eq!(moved(text(5, 0, 2), &cell), at(2, 7));
    assert_eq!(moved(text(6, 0, 2), &cell), at(2, 5));
    assert_eq!(
        moved(
            Step::Split {
                path: path.clone(),
                at: 2
            },
            &cell
        ),
        at(3, 3)
    );
    assert_eq!(
        moved(
            Step::Join {
                path: ParagraphPath::body(0, 1),
                at: 10
            },
            &cell
        ),
        at(1, 15)
    );
    assert_eq!(
        moved(
            Step::Remove {
                path: ParagraphPath::body(0, 0)
            },
            &cell
        ),
        at(1, 5)
    );
    assert_eq!(
        moved(
            Step::Remove {
                path: ParagraphPath::body(1, 0)
            },
            &cell
        ),
        at(2, 5),
        "다른 구역"
    );
}

#[test]
fn 표가_지워지면_칸_안의_자리도_지워진_것이다() {
    let path = ParagraphPath::body(0, 2);
    let cut = Step::Text {
        path: path.clone(),
        at: 5,
        removed: 1,
        inserted: 0,
    };
    assert_eq!(moved(cut, &in_cell(4)), Moved::Deleted(body(2, 5)));
    assert_eq!(moved(Step::Remove { path }, &in_cell(4)), Moved::Deleted(body(2, 0)));
}

#[test]
fn 칸_안의_변화는_그_칸의_자리만_옮긴다() {
    let split = Step::Split {
        path: in_cell(0).path.with_index(1),
        at: 0,
    };
    let after = Position {
        path: in_cell(0).path.with_index(4),
        offset: 4,
    };
    assert_eq!(moved(split.clone(), &in_cell(4)), Moved::To(after));
    let other_cell = Position {
        path: ParagraphPath::inside(&body(2, 5), 0, 3),
        offset: 1,
    };
    for untouched in [other_cell, body(2, 9), body(3, 0)] {
        assert_eq!(moved(split.clone(), &untouched), Moved::To(untouched));
    }
}

#[test]
fn 한_번_지워진_자리는_계속_지워진_자리다() {
    let path = ParagraphPath::body(0, 0);
    let steps = [
        Step::Text {
            path: path.clone(),
            at: 2,
            removed: 4,
            inserted: 0,
        },
        Step::Text {
            path,
            at: 0,
            removed: 0,
            inserted: 1,
        },
    ];
    assert_eq!(
        map_through(&steps, &body(0, 3), Side::After),
        Moved::Deleted(body(0, 3))
    );
    assert_eq!(map_through(&steps, &body(0, 6), Side::After), Moved::To(body(0, 3)));
}

#[test]
fn 끼운_문단과_나뉜_구역의_자리도_따라간다() {
    let insert = Step::Insert {
        path: ParagraphPath::body(0, 2),
        count: 3,
    };
    assert_eq!(moved(insert.clone(), &body(1, 4)), Moved::To(body(1, 4)));
    assert_eq!(moved(insert.clone(), &body(2, 4)), Moved::To(body(5, 4)));
    let Moved::To(cell) = moved(insert, &in_cell(4)) else {
        panic!("칸이 사라졌다")
    };
    assert_eq!(cell.path.owner(), Some((body(5, 5), 1)));

    let split = Step::SplitSection {
        path: ParagraphPath::body(0, 2),
    };
    let at = |section, index| Position {
        path: ParagraphPath::body(section, index),
        offset: 4,
    };
    assert_eq!(moved(split.clone(), &at(0, 1)), Moved::To(at(0, 1)));
    assert_eq!(moved(split.clone(), &at(0, 3)), Moved::To(at(1, 1)));
    assert_eq!(moved(split.clone(), &at(1, 0)), Moved::To(at(2, 0)));
    let Moved::To(cell) = moved(split, &in_cell(4)) else {
        panic!("칸이 사라졌다")
    };
    let owner = Position {
        path: ParagraphPath::body(1, 0),
        offset: 5,
    };
    assert_eq!(cell.path, ParagraphPath::inside(&owner, 1, 3));

    // 문단이 셋인 0번 구역에 1번 구역을 잇는다.
    let join = Step::JoinSection {
        path: ParagraphPath::body(0, 3),
    };
    assert_eq!(moved(join.clone(), &at(0, 2)), Moved::To(at(0, 2)));
    assert_eq!(moved(join.clone(), &at(1, 1)), Moved::To(at(0, 4)));
    assert_eq!(moved(join, &at(2, 1)), Moved::To(at(1, 1)));
}

#[test]
fn 칸을_다시_놓으면_그_안의_자리가_새_칸으로_간다() {
    let step = |places: Vec<ListPlace>| Step::Lists {
        owner: body(2, 5),
        places,
    };
    let at = |list, index| {
        Moved::To(Position {
            path: ParagraphPath::inside(&body(2, 5), list, index),
            offset: 4,
        })
    };
    let keep = ListPlace::At { list: 0, after: 0 };
    // 앞에 줄이 끼어 1번 칸이 4번이 됐다.
    let moved_on = step(vec![keep, ListPlace::At { list: 4, after: 0 }]);
    assert_eq!(moved(moved_on.clone(), &in_cell(4)), at(4, 3));
    assert_eq!(moved(moved_on, &body(2, 6)), Moved::To(body(2, 6)));
    // 0번 칸과 합쳐져 그 칸의 문단 둘 뒤에 놓였다.
    let merged = step(vec![keep, ListPlace::At { list: 0, after: 2 }]);
    assert_eq!(moved(merged, &in_cell(4)), at(0, 5));
    assert_eq!(
        moved(step(vec![keep, ListPlace::Gone]), &in_cell(4)),
        Moved::Deleted(body(2, 5))
    );
}
