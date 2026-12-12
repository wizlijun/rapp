import Foundation
@testable import RappCore

// Fake windows for the `rapp app` tests, built like the control-tree table in
// docs/superpowers/plans/2026-12-12-rapp-app-commands-a-exec.md, noise included. The words are made up.
//
// A turn is `(mine, paragraphs)`. Each paragraph is one string, with a small markup:
// - "# Words"            → an AXHeading (words in the name, level in the value, like the real apps)
// - "- Words"            → a list item; consecutive ones share one AXList
// - "```lang\nline\n…"   → a code block: AXGroup "<lang> code" with two buttons, the language name, one group per line
// - anything else        → an AXGroup holding one AXStaticText
//
// Every window has its input box (value `input`, or the app's empty value) and a "Send message" button
// only while `input` has something besides blanks.

typealias FakeTurn = (mine: Bool, paragraphs: [String])

// MARK: - Building blocks

func axText(_ s: String) -> UINode { UINode("AXStaticText", value: s) }
func axGroup(_ kids: [UINode]) -> UINode { UINode("AXGroup", kids) }
func axGroup(_ name: String, _ kids: [UINode]) -> UINode { UINode("AXGroup", name: name, kids) }
func axButton(_ name: String) -> UINode { UINode("AXButton", name: name) }
/// A heading the way every app showed it on 2026-12-12: words in the name, level in the value.
func axHeading(_ name: String, level: Int = 2) -> UINode {
    UINode("AXHeading", name: name, value: String(level), [axText(name)])
}

/// The nodes for the paragraphs of one turn's body (see the markup above).
func paragraphNodes(_ paragraphs: [String]) -> [UINode] {
    var out: [UINode] = []
    var list: [UINode] = []
    func flushList() {
        if !list.isEmpty { out.append(UINode("AXList", list)); list = [] }
    }
    for p in paragraphs {
        if p.hasPrefix("- ") {
            list.append(axGroup([UINode("AXListMarker", value: "• "), axText(String(p.dropFirst(2)))]))
            continue
        }
        flushList()
        if p.hasPrefix("# ") {
            out.append(axHeading(String(p.dropFirst(2)), level: 3))
        } else if p.hasPrefix("```") {
            var lines = p.components(separatedBy: "\n")
            let lang = String(lines.removeFirst().dropFirst(3))
            out.append(axGroup("\(lang) code", [
                axButton("Open in Claude Code"), axButton("Copy to clipboard"), axText(lang),
            ] + lines.map { axGroup([axText($0)]) }))
        } else {
            out.append(axGroup([axText(p)]))
        }
    }
    flushList()
    return out
}

private func composer(_ box: String, empty: String, input: String, extra: [UINode] = []) -> UINode {
    var kids = [UINode("AXTextArea", name: box, value: input.isEmpty ? empty : input)]
    if !input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { kids.append(axButton("Send message")) }
    return axGroup(kids + extra)
}

extension UINode {
    /// A copy without every node (and its subtree) for which `drop` is true; the root is kept.
    func removingAll(where drop: (UINode) -> Bool) -> UINode {
        var n = self
        n.children = children.filter { !drop($0) }.map { $0.removingAll(where: drop) }
        return n
    }
}

// MARK: - Claude

/// The button of the thinking summary in every Claude reply; the app shows the same words again right after it.
let claudeSummary = "Thought about the question"

/// Claude: the conversation name is the heading right after the "Claude" heading (`title` nil: no such heading).
/// Each turn is a "Message N of M" group with the speaker heading; replies start with the thinking summary
/// and its echo. `busy` names buttons shown beside the input box ("Stop response", "Allow for this session").
func claudeWindow(title: String? = "Weekend plan", turns: [FakeTurn], busy: [String] = [], input: String = "") -> UINode {
    var header = [axHeading("Claude", level: 1)]
    if let title { header.append(axHeading(title, level: 2)) }
    let messages = turns.enumerated().map { i, t -> UINode in
        let first = t.paragraphs.first ?? ""
        let speaker = t.mine ? "You said: \(first)" : "Claude responded: \(first)"
        var kids = [axHeading(speaker)]
        if !t.mine { kids += [axGroup([axButton(claudeSummary)]), axGroup([axText(claudeSummary)])] }
        kids.append(axGroup(paragraphNodes(t.paragraphs)))
        kids.append(axButton("Show message actions"))
        kids.append(UINode("AXToolbar", name: "Message actions", [
            axButton("Copy"), axButton(t.mine ? "Edit" : "Retry"), axText("9:4\(i % 10) AM"),
        ]))
        return axGroup("Message \(i + 1) of \(turns.count)", kids)
    }
    return UINode("AXWindow", name: "Claude", [
        axGroup(header),
        axGroup(messages),
        composer("Write your prompt to Claude", empty: "\n", input: input, extra: busy.map(axButton)),
    ])
}

// MARK: - Antigravity

/// Antigravity: the conversation name is the window title. Turns are flat siblings: "You said" heading, body
/// group, time, buttons; "Agent said" heading, a "Worked for 27s" button, body groups, "Response actions".
/// `working` puts "Agent working" (heading and "Working" text) right after the last turn of mine and a
/// "Cancel (⌃C)" button at the bottom.
func antiWindow(title: String? = "rapp-probe - sotvault - A...", turns: [FakeTurn], working: Bool = false, input: String = "") -> UINode {
    let lastMine = turns.lastIndex { $0.mine }
    var flat: [UINode] = []
    for (i, t) in turns.enumerated() {
        if t.mine {
            flat += [
                axHeading("You said"), axGroup(paragraphNodes(t.paragraphs)), axText("just now"),
                axButton("Copy"), axButton("Undo to this point"),
            ]
        } else {
            flat += [axHeading("Agent said"), axButton("Worked for 27s")]
            flat += paragraphNodes(t.paragraphs).map { $0.role == "AXGroup" ? $0 : axGroup([$0]) }
            flat.append(axGroup("Response actions", [axButton("Copy"), axButton("Good response"), axText("just now")]))
        }
        if working, i == lastMine {
            flat += [axHeading("Agent working"), axText("Working")]
        }
    }
    return UINode("AXWindow", name: title ?? "", [
        axGroup(flat),
        composer("Message input", empty: "", input: input, extra: working ? [axButton("Cancel (⌃C)")] : []),
    ])
}

// MARK: - Grok Bot

/// One Grok Bot turn: an outer group named "<speaker> <time>", holding a group of the same name whose first
/// child is the speaker's name.
func grokTurn(_ speaker: String, at time: String, _ paragraphs: [String]) -> UINode {
    let name = "\(speaker) \(time)"
    return axGroup(name, [axGroup(name, [axText(speaker)] + paragraphNodes(paragraphs))])
}

/// Grok Bot: the conversation name is the first heading (the bot's name; `bot` nil: no heading). Times are
/// 12-hour, like "6:38:50 PM".
func grokWindow(bot: String? = "test", turns: [FakeTurn], input: String = "") -> UINode {
    var kids: [UINode] = []
    if let bot { kids.append(axHeading(bot, level: 1)) }
    kids.append(axGroup(turns.enumerated().map { i, t in
        grokTurn(t.mine ? "You" : (bot ?? "bot"), at: "6:3\(i % 10):0\(i % 10) PM", t.paragraphs)
    }))
    kids.append(composer("Prompt", empty: "\n", input: input))
    return UINode("AXWindow", name: "Grok Bot", kids)
}

// MARK: - Profiles

/// The three shipped profiles from gui/assets/app_actions.json.
func shippedProfiles() throws -> [String: AppProfile] {
    let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().appendingPathComponent("gui/assets/app_actions.json")
    let all = try AppProfile.decodeAll(try Data(contentsOf: url))
    return Dictionary(uniqueKeysWithValues: all.map { ($0.id, $0) })
}

struct MissingProfile: Error { let id: String }

/// One shipped profile by id; throws when the data file has no such app.
func shippedProfile(_ id: String) throws -> AppProfile {
    guard let p = try shippedProfiles()[id] else { throw MissingProfile(id: id) }
    return p
}

func claudeProfile() throws -> AppProfile { try shippedProfile("claude-desktop") }
func antiProfile() throws -> AppProfile { try shippedProfile("antigravity-app") }
func grokProfile() throws -> AppProfile { try shippedProfile("grok-bot") }
