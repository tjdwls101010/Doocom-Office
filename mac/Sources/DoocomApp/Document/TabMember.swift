import AppKit

/// 윈도우의 탭 하나가 되는 것. `Tabs`와 `TabDrag`와 `Closing`은 이 이름으로만 안다.
///
/// 문서를 갖지 않는 구성원도 있다. 그러면 `document`가 없고, 닫을 때 저장할지 묻지 않는다.
@MainActor
protocol TabMember: NSWindowController {
    /// 창틀의 모습. 한 묶음은 함께 바뀐다.
    var options: ViewOptions { get }
    /// 다른 구성원과 창틀의 모습을 맞춘다.
    func wear(_ other: ViewOptions)

    /// 치던 것을 넣는다.
    func finishTyping()
    /// 다른 탭으로 떠난다. 조합하던 글자가 다음 문서에 이어지지 않게 한다.
    func leave()
    /// 앞의 탭이 되기 직전이다. 떠나는 탭과 크기와 모습을 맞춰 둔다.
    func comeForward(from other: any TabMember)
    /// 묶음이 바뀌었다. 제 자리를 다시 본다.
    func followTabs()
    /// 함께 떠 있는 판이 이 탭을 따라 숨고 돌아온다.
    func followPanels(isShown: Bool)

    /// 있을 곳이 정해졌는가
    var isPlaced: Bool { get set }
    /// 묶음을 따라 저절로 된 크기. 사람이 바꾼 것이 아니라 기본값으로 적지 않는다.
    var followedSize: CGSize? { get set }
    /// 혼자 뜰 때의 크기
    func usualSize(on screen: NSScreen?) -> CGSize

    /// 끌어 온 탭을 받는 곳. 없으면 받지 않는다.
    var landing: (any TabLanding)? { get }
}

/// 끌어 온 탭이 놓이는 곳
@MainActor
protocol TabLanding: AnyObject {
    /// 화면의 이 자리에 놓으면 몇째 탭의 앞에 들어가는가. 받을 자리가 아니면 없다.
    func place(atScreen point: NSPoint) -> Int?
    /// 끌어 온 것이 이 자리에 있다고 보인다. 없으면 떠났다.
    func receive(_ point: NSPoint?)
    /// 들어갈 자리를 보이고 있는가
    var isReceiving: Bool { get }
}

extension NSWindow {
    var member: (any TabMember)? { windowController as? any TabMember }
}
