import Foundation

/// 对话里的一轮。
public struct Turn: Equatable {
    public var mine: Bool
    public var text: String

    public init(mine: Bool, text: String) {
        self.mine = mine
        self.text = text
    }
}

/// 窗口里的对话，按文档顺序。怎么分轮看 `profile.reply`。
public func turns(_ window: UINode, profile: AppProfile) -> [Turn] {
    switch profile.reply {
    case .turns: return messageGroups(window)
    case .headingSpans: return headingSpans(window)
    case .stampedGroups:
        guard let bot = profile.conversationTitle(in: window) else { return [] }
        return stampedGroups(window, bot: bot)
    }
}

/// Claude：一个 `Message N of M` 组是一轮，里面的标题说是谁发的。
private func messageGroups(_ node: UINode) -> [Turn] {
    if node.role == "AXGroup", matches(node.name, "^Message \\d+ of \\d+$") {
        if !findAll(NodeSpec(role: "AXHeading", text: "You said:", prefix: true), in: node).isEmpty {
            return [Turn(mine: true, text: plainText(node.children.compactMap(withoutSpeakerHeadings)))]
        }
        if !findAll(NodeSpec(role: "AXHeading", text: "Claude responded:", prefix: true), in: node).isEmpty {
            let body = withoutThoughtEchoes(node).children.compactMap(withoutSpeakerHeadings)
            return [Turn(mine: false, text: plainText(body))]
        }
    }
    return node.children.flatMap(messageGroups)
}

/// 去掉说话人标题；回复里的小节标题是正文，要留着。
private func withoutSpeakerHeadings(_ node: UINode) -> UINode? {
    // 认说话人时名字和值都看，去掉时也一样。
    if node.role == "AXHeading",
       [node.name, node.value].contains(where: { $0.hasPrefix("You said:") || $0.hasPrefix("Claude responded:") }) {
        return nil
    }
    var kept = node
    kept.children = node.children.compactMap(withoutSpeakerHeadings)
    return kept
}

/// 思考摘要是个按钮，Claude 紧跟着又把同一句话放成文字。
/// 只认紧挨着的两个兄弟：前一个除了按钮没有别的字，后一个整个就是按钮的名字。
private func withoutThoughtEchoes(_ node: UINode) -> UINode {
    func buttonNames(_ node: UINode) -> [String] {
        (node.role == "AXButton" ? [node.name] : []) + node.children.flatMap(buttonNames)
    }
    func isEcho(_ next: UINode, of previous: UINode) -> Bool {
        let text = plainText([next])
        return !text.isEmpty && plainText([previous]).isEmpty && buttonNames(previous).contains(text)
    }
    var kept = node
    kept.children = node.children.enumerated().compactMap { index, child in
        if index > 0, isEcho(child, of: node.children[index - 1]) { return nil }
        return withoutThoughtEchoes(child)
    }
    return kept
}

/// Antigravity：没有一轮一组，从说话人标题起的一段兄弟节点是一轮。
private func headingSpans(_ node: UINode) -> [Turn] {
    var found: [Turn] = []
    var mine: Bool?
    var span: [UINode] = []
    func close() {
        guard let who = mine else { return }
        // 我那段里，按钮前的那个文字是发送时间。
        if who, let button = span.firstIndex(where: { $0.role == "AXButton" }),
           button > 0, span[button - 1].role == "AXStaticText" {
            span.remove(at: button - 1)
        }
        found.append(Turn(mine: who, text: plainText(span)))
        mine = nil
        span = []
    }
    for child in node.children {
        if child.role == "AXHeading", child.name == "You said" || child.name == "Agent said" {
            close()
            mine = child.name == "You said"
        } else if (child.role == "AXGroup" && child.name == "Response actions")
                    || (child.role == "AXHeading" && child.name == "Agent working") {
            // 干活状态后面的不是谁的话。
            close()
        } else if mine != nil {
            span.append(child)
        } else {
            found += headingSpans(child)
        }
    }
    close()
    return found
}

/// Grok Bot：`You 时间` / `<bot> 时间` 组是一轮，正文在里面同一前缀、不带时间的组里。
private func stampedGroups(_ node: UINode, bot: String) -> [Turn] {
    let stamp = "^(You|\(NSRegularExpression.escapedPattern(for: bot))) \\d{1,2}:\\d{2}(:\\d{2})?(\\s[AP]M)?$"
    if node.role == "AXGroup", matches(node.name, stamp) {
        let mine = node.name.hasPrefix("You ")
        let prefix = mine ? "You " : bot + " "
        func bodies(_ node: UINode) -> [String] {
            if node.role == "AXGroup", node.name.hasPrefix(prefix), !matches(node.name, stamp) {
                return [plainText(Array(node.children.dropFirst()))] // 第一个子节点是名字标签
            }
            return node.children.flatMap(bodies)
        }
        return [Turn(mine: mine, text: node.children.flatMap(bodies).joined(separator: "\n"))]
    }
    return node.children.flatMap { stampedGroups($0, bot: bot) }
}

private func matches(_ text: String, _ pattern: String) -> Bool {
    text.range(of: pattern, options: .regularExpression) != nil
}

public enum ReplyLookup: Equatable {
    case messageMissing, foreignMessage, noReply
    case reply(String)
}

/// 本次发的话后面的回复。
public func replyAfter(_ sent: String, in turns: [Turn]) -> ReplyLookup {
    // 长消息 app 可能截断显示，所以只比去掉空白后的前 100 字。
    func key(_ text: String) -> String { String(text.filter { !$0.isWhitespace }.prefix(100)) }
    let wanted = key(sent)
    guard !wanted.isEmpty, let at = turns.lastIndex(where: { $0.mine && key($0.text) == wanted }) else {
        return .messageMissing
    }
    let later = turns[(at + 1)...]
    if later.contains(where: \.mine) { return .foreignMessage }
    // 还没出字的回复（只有按钮、摘要）不算回复。
    let reply = later.map(\.text).filter { !$0.isEmpty }.joined(separator: "\n\n")
    return reply.isEmpty ? .noReply : .reply(reply)
}
