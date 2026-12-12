import Foundation

/// One turn of a conversation as the window shows it: who said it and the words a reader sees.
public struct Turn: Equatable {
    public var mine: Bool
    public var text: String

    public init(mine: Bool, text: String) { self.mine = mine; self.text = text }
}

/// The turns in `window`, oldest first, cut the way `profile.turns` says. Turns with no words are kept.
public func turns(_ window: UINode, profile: AppProfile) -> [Turn] {
    switch profile.turns {
    case .messageGroups: return messageGroupTurns(window)
    case .headingSpans: return headingSpanTurns(window)
    case .stampedGroups:
        guard let bot = profile.conversationTitle(in: window) else { return [] }
        return stampedGroupTurns(window, bot: bot)
    }
}

// MARK: - messageGroups (Claude)

private let mineHeading = "You said:"
private let theirsHeading = "Claude responded:"

private func messageGroupTurns(_ window: UINode) -> [Turn] {
    let pattern = regex("^Message \\d+ of \\d+$")
    return outermostGroups(in: window) { matches(pattern, $0.name) }.compactMap { group in
        let mine: Bool
        if !findAll(NodeSpec(role: "AXHeading", text: mineHeading, prefix: true), in: group).isEmpty {
            mine = true
        } else if !findAll(NodeSpec(role: "AXHeading", text: theirsHeading, prefix: true), in: group).isEmpty {
            mine = false
        } else {
            return nil
        }
        return Turn(mine: mine, text: readText([withoutSpeakersAndEchoes(group)]))
    }
}

private func isSpeakerHeading(_ n: UINode) -> Bool {
    n.role == "AXHeading" && [mineHeading, theirsHeading].contains { n.name.hasPrefix($0) || n.value.hasPrefix($0) }
}

/// Drops the speaker headings and, under every parent, the thinking summary's echo: when child i holds
/// exactly one button (named X) and no words besides, a sibling right after it that reads exactly X goes.
private func withoutSpeakersAndEchoes(_ n: UINode) -> UINode {
    let kids = n.children.filter { !isSpeakerHeading($0) }.map(withoutSpeakersAndEchoes)
    var kept: [UINode] = []
    var i = 0
    while i < kids.count {
        kept.append(kids[i])
        if let x = loneButtonName(kids[i]), i + 1 < kids.count, readText([kids[i + 1]]) == x {
            i += 2
        } else {
            i += 1
        }
    }
    var out = n
    out.children = kept
    return out
}

/// The name of the one button inside `n` when that button is all `n` holds that has words; else nil.
private func loneButtonName(_ n: UINode) -> String? {
    guard n.role != "AXButton" else { return nil }
    let buttons = paths(ofRole: "AXButton", in: n)
    guard buttons.count == 1, let b = node(at: buttons[0], in: n),
          !b.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
          readText([n]).isEmpty else { return nil }
    return b.name
}

// MARK: - headingSpans (Antigravity)

private let spanStarts: Set<String> = ["You said", "Agent said"]
private let spanEnds: Set<String> = ["You said", "Agent said", "Agent working"]
private let responseActions = "Response actions"

private func headingSpanTurns(_ window: UINode) -> [Turn] {
    paths(ofRole: "AXHeading", in: window).compactMap { path -> Turn? in
        guard let last = path.last, let h = node(at: path, in: window), spanStarts.contains(h.name),
              let parent = node(at: Array(path.dropLast()), in: window) else { return nil }
        var body: [UINode] = []
        for sib in parent.children[(last + 1)...] {
            if sib.role == "AXHeading", spanEnds.contains(sib.name) { break }
            if sib.role == "AXGroup", sib.name == responseActions { break }
            if sib.role == "AXGroup" { body.append(sib) }
        }
        return Turn(mine: h.name == "You said", text: readText(body))
    }
}

// MARK: - stampedGroups (Grok Bot)

private func stampedGroupTurns(_ window: UINode, bot: String) -> [Turn] {
    let speakers = "(You|\(NSRegularExpression.escapedPattern(for: bot)))"
    let pattern = regex("^\(speakers) \\d{1,2}:\\d{2}(:\\d{2})?(\\s[AP]M)?$")
    return outermostGroups(in: window) { matches(pattern, $0.name) }.map { group in
        let mine = group.name.hasPrefix("You ")
        let speaker = mine ? "You " : bot + " "
        let inner = paths(ofRole: "AXGroup", in: group).dropFirst()
            .lazy.compactMap { node(at: $0, in: group) }.first { $0.name.hasPrefix(speaker) }
        return Turn(mine: mine, text: inner.map { readText(Array($0.children.dropFirst())) } ?? "")
    }
}

// MARK: - Helpers

/// Groups for which `test` holds, in document order; nothing inside a group already taken is looked at.
private func outermostGroups(in root: UINode, _ test: (UINode) -> Bool) -> [UINode] {
    var out: [UINode] = []
    func walk(_ n: UINode) {
        if n.role == "AXGroup", test(n) { out.append(n); return }
        n.children.forEach(walk)
    }
    walk(root)
    return out
}

private func regex(_ pattern: String) -> NSRegularExpression {
    // The patterns are built here from fixed text and escaped names, so they always compile.
    try! NSRegularExpression(pattern: pattern)
}

private func matches(_ re: NSRegularExpression, _ s: String) -> Bool {
    re.firstMatch(in: s, range: NSRange(s.startIndex..., in: s)) != nil
}

// MARK: - Which reply answers what was sent

/// What came after the message that was sent.
public enum ReplyLookup: Equatable {
    /// The message is not among my turns.
    case messageMissing
    /// Another turn of mine came after it: someone else spoke in this conversation.
    case foreign
    /// Nothing with words has come back yet.
    case noReply
    /// The replies after it, joined with a blank line.
    case reply(String)
}

/// Two texts are the same message when, with every blank taken out, their first 100 characters are equal
/// and not empty (apps show long messages cut short).
private func sameStart(_ a: String, _ b: String) -> Bool {
    func key(_ s: String) -> String { String(s.filter { !$0.isWhitespace }.prefix(100)) }
    let k = key(a)
    return !k.isEmpty && k == key(b)
}

/// The reply to `sent`: found from the last turn of mine that matches it.
public func replyAfter(_ sent: String, in turns: [Turn]) -> ReplyLookup {
    guard let at = turns.lastIndex(where: { $0.mine && sameStart($0.text, sent) }) else { return .messageMissing }
    let after = turns[(at + 1)...]
    if after.contains(where: \.mine) { return .foreign }
    let replies = after.map(\.text).filter { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    return replies.isEmpty ? .noReply : .reply(replies.joined(separator: "\n\n"))
}
