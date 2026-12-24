use std::{
    panic::resume_unwind,
    sync::atomic::{AtomicUsize, Ordering},
};

/// 결과는 들어온 순서대로다.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let next = AtomicUsize::new(0);
    // 몫을 미리 나누면 큰 문서가 몰린 한 곳을 나머지가 기다린다. 손이 빈 쪽이 다음 것을 가져간다.
    let take = || {
        let own = std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed));
        let own = own.map_while(|index| Some((index, work(items.get(index)?))));
        own.collect::<Vec<(usize, R)>>()
    };
    let mut finished: Vec<(usize, R)> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads).map(|_| scope.spawn(take)).collect();
        let finished = running
            .into_iter()
            .map(|handle| handle.join().unwrap_or_else(|panic| resume_unwind(panic)));
        finished.flatten().collect()
    });
    finished.sort_by_key(|(index, _)| *index);
    finished.into_iter().map(|(_, own)| own).collect()
}
