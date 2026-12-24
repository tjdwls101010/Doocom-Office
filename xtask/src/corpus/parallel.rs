use std::panic::resume_unwind;

/// 결과는 들어온 순서대로다.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        let work = &work;
        // 큰 문서가 한곳에 몰리지 않게 번갈아 나눈다.
        let share =
            |start| scope.spawn(move || items.iter().skip(start).step_by(threads).map(work).collect::<Vec<R>>());
        let running: Vec<_> = (0..threads).map(share).collect();
        let finished = running
            .into_iter()
            .map(|handle| handle.join().unwrap_or_else(|panic| resume_unwind(panic)));
        let mut shares: Vec<_> = finished.map(Vec::into_iter).collect();
        (0..items.len())
            .filter_map(|index| shares[index % threads].next())
            .collect()
    })
}
