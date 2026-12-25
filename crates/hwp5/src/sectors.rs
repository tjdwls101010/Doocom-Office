//! 복합 파일의 할당표를 바로잡는다. 쓰이지 않는 섹터를 "비었다"가 아닌 값(0이나 사슬의 끝)으로 적는 프로그램이 있다. 한글은 쓰이는 사슬만 따라가 여는데, `cfb`는 그런 표를 깨진 것으로 본다. 내용에는 손대지 않는다.

use crate::record::u32_at;

const FREE: u32 = 0xFFFF_FFFF;
const TABLE: u32 = 0xFFFF_FFFD;
const TABLE_LIST: u32 = 0xFFFF_FFFC;
/// 이보다 작은 스트림은 작은 섹터에 모아 둔다.
const SMALL: usize = 4096;
const SMALL_SECTOR: usize = 64;
/// 머리에 바로 적힌 할당표 섹터의 수와 그 자리
const LISTED: usize = 109;
const LISTED_AT: usize = 76;
/// 목록의 항목 하나의 크기와, 항목의 갈래
const ENTRY: usize = 128;
const STREAM: u8 = 2;
const ROOT: u8 = 5;

/// 쓰이지 않는 섹터를 비었다고 고쳐 적은 파일. 쓰이는 사슬이 끊겼거나 섞였으면 `None`이다.
pub fn mended(bytes: &[u8]) -> Option<Vec<u8>> {
    let traced = Traced::of(bytes)?;
    let size = traced.size;
    let mut out = bytes.to_vec();
    for (table, places) in [(&traced.table, &traced.places), (&traced.small, &traced.small_places)] {
        for (index, own) in table.next.iter().enumerate() {
            let wanted = if table.used[index] { *own } else { FREE };
            let start = (places[index / (size / 4)] as usize + 1) * size + index % (size / 4) * 4;
            out[start..start + 4].copy_from_slice(&wanted.to_le_bytes());
        }
    }
    Some(out)
}

/// 스트림마다 제 섹터를 따로 가지고, 적힌 길이만큼 있는가. 아니면 한 스트림을 고치다 다른 스트림을 덮을 수 있다.
pub fn is_sound(bytes: &[u8]) -> bool {
    Traced::of(bytes).is_some()
}

/// 쓰이는 사슬을 모두 따라간 것
struct Traced {
    size: usize,
    table: Table,
    /// 할당표가 있는 섹터들
    places: Vec<u32>,
    small: Table,
    small_places: Vec<u32>,
}

impl Traced {
    fn of(bytes: &[u8]) -> Option<Traced> {
        let size = match bytes.get(30..32)? {
            [9, 0] => 512,
            [12, 0] => 4096,
            _ => return None,
        };
        let count = (bytes.len() / size).checked_sub(1)?;
        let at = |sector: u32| Some((usize::try_from(sector).ok().filter(|own| *own < count)? + 1) * size);
        // 할당표가 있는 섹터들: 머리에 적힌 것과, 그 뒤로 이어지는 목록. 같은 섹터가 두 번 나오면 깨진 것이다. 막지 않으면 작은 파일이 표를 끝없이 늘린다.
        let mut held = vec![false; count];
        let mut hold = |sector: u32| {
            let own = held.get_mut(usize::try_from(sector).ok()?)?;
            (!std::mem::replace(own, true)).then_some(())
        };
        let wanted = u32_at(bytes, 44)? as usize;
        let mut places: Vec<u32> = (0..LISTED)
            .filter_map(|own| u32_at(bytes, LISTED_AT + own * 4))
            .collect();
        let mut lists = vec![];
        let mut next = u32_at(bytes, 68)?;
        while next < TABLE_LIST {
            hold(next)?;
            lists.push(next);
            let start = at(next)?;
            let last = size / 4 - 1;
            places.extend((0..last).filter_map(|own| u32_at(bytes, start + own * 4)));
            next = u32_at(bytes, start + last * 4)?;
        }
        places.truncate(wanted);
        places.iter().try_for_each(|own| hold(*own))?;
        let entries = |places: &[u32]| -> Option<Vec<u32>> {
            let mut out = vec![];
            for own in places {
                let start = at(*own)?;
                out.extend((0..size / 4).filter_map(|own| u32_at(bytes, start + own * 4)));
            }
            Some(out)
        };

        let mut table = Table::new(entries(&places)?, count);
        // 표 자신이 있는 섹터는 스트림의 것이 될 수 없다.
        for (sectors, mark) in [(&places, TABLE), (&lists, TABLE_LIST)] {
            for own in sectors {
                let index = *own as usize;
                *table.used.get_mut(index)? = true;
                table.next[index] = mark;
            }
        }
        let directory = table.chain(u32_at(bytes, 48)?)?;
        let small_places = table.chain(u32_at(bytes, 60)?)?;
        let mut small = Table::new(entries(&small_places)?, usize::MAX);
        for sector in directory {
            for own in bytes.get(at(sector)?..)?.get(..size)?.as_chunks::<ENTRY>().0 {
                let (kind, first) = (own[66], u32_at(own, 116)?);
                // 섹터가 512바이트인 판은 길이의 위 4바이트에 찌꺼기가 있어도 된다.
                let high = if size == 512 { 0 } else { u32_at(own, 124)? };
                let length = usize::try_from(u64::from(high) << 32 | u64::from(u32_at(own, 120)?)).ok()?;
                let held = match kind {
                    STREAM | ROOT if length == 0 => continue,
                    STREAM if length < SMALL => small.chain(first)?.len() * SMALL_SECTOR,
                    STREAM | ROOT => table.chain(first)?.len() * size,
                    _ => continue,
                };
                if held < length {
                    return None;
                }
            }
        }
        Some(Traced {
            size,
            table,
            places,
            small,
            small_places,
        })
    }
}

/// 섹터마다 다음 섹터를 적은 표
struct Table {
    next: Vec<u32>,
    used: Vec<bool>,
    /// 파일에 있는 섹터의 수
    count: usize,
}

impl Table {
    fn new(next: Vec<u32>, count: usize) -> Table {
        Table {
            used: vec![false; next.len()],
            next,
            count,
        }
    }

    /// `first`에서 이어지는 섹터들. 다른 사슬과 겹치면 어느 쪽이 맞는지 알 수 없으므로 `None`이다.
    fn chain(&mut self, first: u32) -> Option<Vec<u32>> {
        let mut out = vec![];
        let mut sector = first;
        while sector < TABLE_LIST {
            let index = usize::try_from(sector).ok().filter(|own| *own < self.count)?;
            if std::mem::replace(self.used.get_mut(index)?, true) {
                return None;
            }
            out.push(sector);
            sector = self.next[index];
        }
        Some(out)
    }
}
