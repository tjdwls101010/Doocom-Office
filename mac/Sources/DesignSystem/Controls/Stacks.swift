import AppKit

/// 가로로 늘어놓는다.
@MainActor
public func row(_ views: [NSView], spacing: CGFloat = Space.small, align: NSLayoutConstraint.Attribute = .centerY) -> NSStackView {
    let stack = NSStackView(views: views)
    (stack.orientation, stack.spacing, stack.alignment) = (.horizontal, spacing, align)
    stack.setHuggingPriority(.defaultHigh, for: .vertical)
    return stack
}

/// 세로로 쌓는다.
@MainActor
public func column(_ views: [NSView], spacing: CGFloat = Space.small, align: NSLayoutConstraint.Attribute = .leading) -> NSStackView {
    let stack = NSStackView(views: views)
    (stack.orientation, stack.spacing, stack.alignment) = (.vertical, spacing, align)
    return stack
}

/// 남는 폭을 차지하는 빈칸
@MainActor
public func spacer() -> NSView {
    let view = NSView()
    view.setContentHuggingPriority(.init(1), for: .horizontal)
    view.setContentCompressionResistancePriority(.init(1), for: .horizontal)
    return view
}

extension NSView {
    /// 부모의 네 변에 붙인다.
    public func pin(to parent: NSView, insets: NSEdgeInsets = NSEdgeInsets()) {
        translatesAutoresizingMaskIntoConstraints = false
        if superview !== parent { parent.addSubview(self) }
        NSLayoutConstraint.activate([
            topAnchor.constraint(equalTo: parent.topAnchor, constant: insets.top),
            leadingAnchor.constraint(equalTo: parent.leadingAnchor, constant: insets.left),
            trailingAnchor.constraint(equalTo: parent.trailingAnchor, constant: -insets.right),
            bottomAnchor.constraint(equalTo: parent.bottomAnchor, constant: -insets.bottom),
        ])
    }

    @discardableResult
    public func fixed(width: CGFloat? = nil, height: CGFloat? = nil) -> Self {
        translatesAutoresizingMaskIntoConstraints = false
        width.map { widthAnchor.constraint(equalToConstant: $0).isActive = true }
        height.map { heightAnchor.constraint(equalToConstant: $0).isActive = true }
        return self
    }
}
