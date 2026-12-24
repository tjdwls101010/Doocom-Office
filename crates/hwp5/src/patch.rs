//! 원본 레코드에서 바뀐 값만 고친다. 우리가 모르는 비트와 바이트는 원본대로 남는다.

/// 원본에 있던 모르는 값을 남기지 못했을 때 저장 보고에 적는 말
pub const UNKNOWN: &str = "원본에 있던 뜻을 모르는 값";

/// 두 뜻이 다르게 적히는 비트만 원본에서 뒤집는다. 나머지 비트와, 우리가 쓰는 것보다 뒤에 있는 바이트는 원본대로 남는다. 옛 판의 짧은 레코드는 짧은 채로 둔다.
pub fn flipped(raw: &[u8], old: &[u8], new: &[u8]) -> Option<Vec<u8>> {
    if old.len() != new.len() {
        return None;
    }
    let mut out = raw.to_vec();
    for (byte, (old, new)) in out.iter_mut().zip(old.iter().zip(new)) {
        *byte ^= old ^ new;
    }
    Some(out)
}

/// 값 하나를 적은 레코드. `old`는 원본의 바이트와 그 뜻이다. 모르는 값을 남길 수 없으면 새로 쓰고 `lost`에 적는다.
pub fn settled<T: PartialEq>(
    old: Option<(&[u8], &T)>,
    new: &T,
    write: impl Fn(&T) -> Vec<u8>,
    read: impl Fn(&[u8]) -> Option<T>,
    lost: &mut Vec<String>,
) -> Vec<u8> {
    let Some((raw, was)) = old else { return write(new) };
    if was == new {
        return raw.to_vec();
    }
    let (before, after) = (write(was), write(new));
    let fits = |data: &Vec<u8>| read(data).as_ref() == Some(new);
    if let Some(patched) = flipped(raw, &before, &after).filter(fits) {
        return patched;
    }
    // 모르는 번호가 있던 칸은 비트만 뒤집으면 엉뚱한 번호가 된다. 그런 칸은 바이트째 바꾼다.
    if before.len() == after.len() {
        // 옛 판의 짧은 레코드에는 바뀐 값의 자리가 없기도 하다. 그때는 지금 판의 길이로 늘린다.
        let mut long = raw.to_vec();
        long.extend(after.iter().skip(raw.len()));
        let mut overwritten = false;
        for (at, (before, after)) in before.iter().zip(&after).enumerate() {
            if before != after {
                overwritten |= raw.get(at).is_some_and(|byte| byte != before);
                long[at] = *after;
            }
        }
        if fits(&long) {
            lost.extend(overwritten.then(|| UNKNOWN.into()));
            return long;
        }
    }
    if raw != before {
        lost.push(UNKNOWN.into());
    }
    after
}
