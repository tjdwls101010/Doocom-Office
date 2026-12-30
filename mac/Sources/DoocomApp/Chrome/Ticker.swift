import AppKit

/// '3분 전'처럼 시간이 가면 저절로 달라지는 글을 보이는 것
@MainActor
protocol Ticks: AnyObject { func tick() }

/// 타이머는 부를 것을 붙든다. 화면의 부품을 그대로 주면 닫은 창과 문서가 사라지지 않는다.
@MainActor
final class Ticker: NSObject {
    private weak var owner: (any Ticks)?
    private init(_ owner: any Ticks) { self.owner = owner }
    @objc private func tick(_ timer: Timer) { if let owner { owner.tick() } else { timer.invalidate() } }

    /// 15초마다 부른다. 분으로 세는 글이라 그보다 자주 볼 까닭이 없다.
    static func start(for owner: any Ticks) -> Timer {
        let own = Timer(timeInterval: 15, target: Ticker(owner), selector: #selector(tick), userInfo: nil, repeats: true)
        RunLoop.main.add(own, forMode: .common)
        return own
    }
}
