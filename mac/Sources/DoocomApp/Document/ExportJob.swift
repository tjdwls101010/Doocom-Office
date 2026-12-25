import Foundation

/// 뒤에서 파일을 만드는 일 하나. 떼어 낸 쪽들로 하므로 그사이 문서를 고쳐도 되고, 쪽 사이에서 멈출 수 있다.
@MainActor
final class ExportJob {
    enum End {
        /// 만든 파일의 수
        case done(Int)
        case stopped(Int)
        case failed(String, made: Int)
    }

    /// 진행과 멈춤을 두 스레드가 함께 본다.
    private final class Shared: @unchecked Sendable {
        private let lock = NSLock()
        private var stops = false
        private var told = Date.distantPast
        var isStopped: Bool { lock.withLock { stops } }
        func stop() { lock.withLock { stops = true } }
        /// 화면은 1초에 스무 번이면 넉넉하다. 쪽마다 고치면 짧은 쪽들에서 주 스레드가 밀린다.
        func isDue(_ now: Date) -> Bool {
            lock.withLock {
                guard now.timeIntervalSince(told) > 0.05 else { return false }
                told = now
                return true
            }
        }
    }

    /// 앱을 끝내기 전에 기다릴 일의 수
    private(set) static var running = 0
    static var onIdle: () -> Void = {}

    private let shared = Shared()
    var onProgress: (_ done: Int, _ count: Int) -> Void = { _, _ in }

    /// 사람이 멈추기를 눌렀다. 하던 쪽까지만 하고 멈춘다.
    func stop() { shared.stop() }

    /// `work`는 다른 스레드에서 돈다. 한 쪽을 마칠 때마다 준 함수를 부르고, 거짓이면 그만둔다. 만든 파일의 수를 돌려준다.
    func run(_ work: @escaping @Sendable (_ goesOn: @escaping (_ done: Int, _ count: Int) -> Bool) throws -> Int, finish: @escaping @MainActor (End) -> Void) {
        Self.running += 1
        let shared = shared
        let tell: @Sendable (Int, Int) -> Void = { [weak self] done, count in RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated { self?.onProgress(done, count) } } }
        DispatchQueue.global(qos: .userInitiated).async {
            let end: End
            do {
                let count = try work { done, count in
                    if done == count || shared.isDue(Date()) { tell(done, count) }
                    return !shared.isStopped
                }
                end = .done(count)
            } catch let stopped as Interrupted { end = stopped.reason.map { .failed($0, made: stopped.made) } ?? .stopped(stopped.made) } catch is CancellationError { end = .stopped(0) } catch { end = .failed(error.localizedDescription, made: 0) }
            RunLoop.main.perform(inModes: [.common]) {
                MainActor.assumeIsolated {
                    Self.running -= 1
                    finish(end)
                    if Self.running == 0 { Self.onIdle() }
                }
            }
        }
    }

    /// 여럿을 만들다 멈췄다. 이미 만든 것은 둔다. `reason`이 없으면 사람이 멈춘 것이다.
    struct Interrupted: Error {
        let made: Int
        let reason: String?
    }
}
