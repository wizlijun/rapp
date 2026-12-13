import Foundation
@testable import RappCore

// Fake windows for the `rapp app` tests, built like the control-tree table in
// docs/superpowers/plans/2026-12-12-rapp-app-commands-a-exec.md, noise included. The words are made up.
//
// A turn is `(mine, paragraphs)`. Each paragraph is one string, with a small markup:
// - "# Words"            → an AXHeading (words in the name, level in the value, like the real apps)
// - "- Words"            → a list item; consecutive ones share one AXList
// - "```lang\nline\n…"   → a code block (see `CodeStyle`), one group per line
// - anything else        → an AXGroup holding the paragraph's text
// Inside a paragraph or list item, "[[words]]" is a link: AXLink named "words" whose children split the words
// into two AXStaticTexts (as Antigravity showed "示例链" + "接").
//
// Every window has its input box (value `input`, or the app's empty value) and a "Send message" button
// only while `input` has something besides blanks. Antigravity's box also holds its words as children (an
// AXGroup, with an AXStaticText while there are words), and its value can be made stale.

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

/// How an app draws a code block.
enum CodeStyle {
    /// Claude: AXGroup "<lang> code" with "Open in Claude Code" and "Copy to clipboard", then the language name.
    case claude
    /// Antigravity: AXGroup holding an empty AXGroup, "At mention code block" and "Copy code".
    case antigravity
}

/// The inline nodes of one line of text; "[[words]]" becomes a link.
func inlineNodes(_ s: String) -> [UINode] {
    var out: [UINode] = []
    var rest = Substring(s)
    while let open = rest.range(of: "[["), let close = rest[open.upperBound...].range(of: "]]") {
        if open.lowerBound > rest.startIndex { out.append(axText(String(rest[..<open.lowerBound]))) }
        let words = String(rest[open.upperBound..<close.lowerBound])
        out.append(UINode("AXLink", name: words, words.count > 1
            ? [axText(String(words.dropLast())), axText(String(words.suffix(1)))] : [axText(words)]))
        rest = rest[close.upperBound...]
    }
    if !rest.isEmpty || out.isEmpty { out.append(axText(String(rest))) }
    return out
}

/// The nodes for the paragraphs of one turn's body (see the markup above).
func paragraphNodes(_ paragraphs: [String], code: CodeStyle = .claude) -> [UINode] {
    var out: [UINode] = []
    var list: [UINode] = []
    func flushList() {
        if !list.isEmpty { out.append(UINode("AXList", list)); list = [] }
    }
    for p in paragraphs {
        if p.hasPrefix("- ") {
            list.append(axGroup([UINode("AXListMarker", value: "• ")] + inlineNodes(String(p.dropFirst(2)))))
            continue
        }
        flushList()
        if p.hasPrefix("# ") {
            out.append(axHeading(String(p.dropFirst(2)), level: 3))
        } else if p.hasPrefix("```") {
            var lines = p.components(separatedBy: "\n")
            let lang = String(lines.removeFirst().dropFirst(3))
            let rows = lines.map { axGroup([axText($0)]) }
            switch code {
            case .claude:
                out.append(axGroup("\(lang) code", [
                    axButton("Open in Claude Code"), axButton("Copy to clipboard"), axText(lang),
                ] + rows))
            case .antigravity:
                out.append(axGroup([axGroup([]), axButton("At mention code block"), axButton("Copy code")] + rows))
            }
        } else {
            out.append(axGroup(inlineNodes(p)))
        }
    }
    flushList()
    return out
}

private func composer(_ box: String, empty: String, input: String, extra: [UINode] = [],
                      textChildren: Bool = false, staleValue: String? = nil) -> UINode {
    let words = textChildren ? [axGroup(input.isEmpty ? [] : [axText(input)])] : []
    var kids = [UINode("AXTextArea", name: box, value: staleValue ?? (input.isEmpty ? empty : input), words)]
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
/// Each turn is a "Message N of M" group with the speaker heading (level 3): for my turns a direct child, for
/// replies one level down inside the group's first child (as on the live app, 2026-12-13); replies start with
/// the thinking summary and its echo. `busy` names buttons shown beside the input box ("Stop response", "Allow for this session").
func claudeWindow(title: String? = "Weekend plan", turns: [FakeTurn], busy: [String] = [], input: String = "") -> UINode {
    var header = [axHeading("Claude", level: 1)]
    if let title { header.append(axHeading(title, level: 2)) }
    let messages = turns.enumerated().map { i, t -> UINode in
        let first = t.paragraphs.first ?? ""
        let speaker = t.mine ? "You said: \(first)" : "Claude responded: \(first)"
        var kids: [UINode]
        if t.mine {
            kids = [axHeading(speaker, level: 3), axGroup(paragraphNodes(t.paragraphs))]
        } else {
            kids = [axGroup([
                axHeading(speaker, level: 3),
                axGroup([axButton(claudeSummary)]), axGroup([axText(claudeSummary)]),
                axGroup(paragraphNodes(t.paragraphs)),
            ])]
        }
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
/// group, time, buttons; "Agent said" heading, a "Worked for 27s" button, then the reply's nodes as direct
/// siblings (headings and lists too, as seen on the real app 2026-12-12), "Response actions".
/// "You said" has level 5 and "Agent said" level 6, as on the device.
/// `working` puts "Agent working" (heading and "Working" text) right after the last turn of mine and a
/// "Cancel (⌃C)" button at the bottom. The input box's children follow `input`; its value is `staleValue` when
/// given (the value went stale on the real app while the children stayed right).
func antiWindow(title: String? = "rapp-probe - sotvault - A...", turns: [FakeTurn], working: Bool = false, input: String = "",
                staleValue: String? = nil) -> UINode {
    let lastMine = turns.lastIndex { $0.mine }
    var flat: [UINode] = []
    for (i, t) in turns.enumerated() {
        if t.mine {
            flat += [
                axHeading("You said", level: 5), axGroup(paragraphNodes(t.paragraphs, code: .antigravity)), axText("just now"),
                axButton("Copy"), axButton("Undo to this point"),
            ]
        } else {
            flat += [axHeading("Agent said", level: 6), axButton("Worked for 27s")]
            flat += paragraphNodes(t.paragraphs, code: .antigravity)
            flat.append(axGroup("Response actions", [
                axButton("Copy"), axButton("Fork Conversation"), UINode("AXCheckBox", name: "Good response"),
                UINode("AXCheckBox", name: "Bad response"), axText("1m ago"),
            ]))
        }
        if working, i == lastMine {
            flat += [axHeading("Agent working", level: 6), axText("Working")]
        }
    }
    return UINode("AXWindow", name: title ?? "", [
        axGroup(flat),
        composer("Message input", empty: "", input: input, extra: working ? [axButton("Cancel (⌃C)")] : [],
                 textChildren: true, staleValue: staleValue),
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

/// The input box's path in the fake driver's window.
func inputPath(_ d: FakeDriver) -> [Int] { paths(ofRole: "AXTextArea", in: d.window())[0] }


// MARK: - Fake driver

/// What the code under test asked the fake driver to do (reads and pauses are not listed).
enum FakeCall: Equatable {
    case restore, minimize, activateAndReturn, focus, press, dismissPopup
    case setValue(String)
    case type(String)
    case backspace(Int)
    case key(BoxKey)
}

/// A pretend app window for `performSend` and the request tests: the window is rebuilt from its state on every
/// `snapshot()` with the fake windows above, and every action changes that state the way the real app would.
final class FakeDriver: AppDriver {
    enum App { case claude, anti, grok }

    let app: App
    // The window.
    var title: String?
    var turns: [FakeTurn]
    /// Claude: "Stop response" shown; Antigravity: "Agent working"; Grok Bot has no sign.
    var busy = false
    var input: String
    var hasWindow = true
    var isMinimized = false
    var showSendButton = true
    /// Antigravity: the input box's value stays this whatever is typed (its children follow the real words).
    var staleValue: String?
    /// The tree holds only the latest this many turns (Claude drops the oldest in a long conversation).
    var keepLastTurns: Int?
    // What goes wrong.
    /// `setValue` says yes and changes nothing (Antigravity).
    var setValueIgnored = false
    /// `setValue` says no and changes nothing.
    var setValueFails = false
    /// After `restore()`, this many snapshots still show no input box.
    var hideInputAfterRestore = 0
    /// Typing loses everything outside the BMP (emoji, rare characters).
    var typeDropsAstral = false
    /// The next this many writes (`setValue` or `type`) lose their last character.
    var lossyWrites = 0
    var focusFails = false
    /// Typing goes nowhere.
    var typeIgnored = false
    var backspaceIgnored = false
    /// How a completion menu behaves once one opens (see `menuTriggers`).
    enum Menu {
        /// The app reports the menu as focused (the focus read fails, setting the focus does not stick), but the
        /// keys still go into the box; a blank typed or Escape closes it.
        case readsFocus
        /// The menu takes the keys into its own search line until Escape; the box gets nothing.
        case takesKeys
    }
    var menu: Menu?
    /// Typing one of these at the start of the box or right after a blank opens `menu`.
    var menuTriggers: Set<Character> = ["/"]
    /// A menu is open, and what was typed into its own search line (`.takesKeys`).
    private(set) var menuOpen = false
    private(set) var menuQuery = ""
    var pressClearsBox = true
    var pressAddsTurn = true
    /// Delete, Return and Esc do nothing.
    var keysIgnored = false
    /// Esc empties the box.
    var escClears = false
    /// Return sends what the box holds (when it holds more than blanks), like pressing the send button.
    var enterSends = true
    /// Values handed out one per call; the last one repeats.
    var idle: [Double] = [600]
    var frontmost: [Bool] = [false]
    /// Snapshot number n (1-based) comes back cut short (the reader hit its limits).
    var cutSnapshot: (Int) -> Bool = { _ in false }
    /// Runs before snapshot number n (1-based) is built.
    var beforeSnapshot: ((Int) -> Void)?
    /// Runs after each action has taken effect.
    var afterCall: ((FakeCall) -> Void)?
    var onPause: ((Double) -> Void)?
    // What happened.
    private(set) var calls: [FakeCall] = []
    private(set) var pauses: [Double] = []
    private(set) var snapshots = 0
    /// The input box has the keyboard focus (set by `focus`; a test may take it away).
    var focused = false
    /// Moved by pauses and by typing (16 ms a character, like the real key pairs 8 ms apart).
    private(set) var clock: TimeInterval = 0
    private var hiddenSnapshotsLeft = 0
    /// Antigravity after a restore: typing goes nowhere until the app is activated once.
    private var restoredNotActivated = false

    init(_ app: App, title: String?, turns: [FakeTurn] = [], input: String = "") {
        self.app = app; self.title = title; self.turns = turns; self.input = input
    }

    func window() -> UINode {
        let turns = keepLastTurns.map { Array(self.turns.suffix($0)) } ?? self.turns
        var w: UINode
        switch app {
        case .claude: w = claudeWindow(title: title, turns: turns, busy: busy ? ["Stop response"] : [], input: input)
        case .anti: w = antiWindow(title: title, turns: turns, working: busy, input: input, staleValue: staleValue)
        case .grok: w = grokWindow(bot: title, turns: turns, input: input)
        }
        if !showSendButton || isMinimized { w = w.removingAll { $0.role == "AXButton" && $0.name == "Send message" } }
        // Minimized: the tree is not kept up to date; the input box cannot be read.
        if isMinimized { w = w.removingAll { $0.role == "AXTextArea" } }
        return w
    }

    private func next<T>(_ values: inout [T]) -> T { values.count > 1 ? values.removeFirst() : values[0] }
    private func isInput(_ path: [Int]) -> Bool { node(at: path, in: window())?.role == "AXTextArea" }
    private func isSend(_ path: [Int]) -> Bool {
        guard let n = node(at: path, in: window()) else { return false }
        return n.role == "AXButton" && n.name == "Send message"
    }
    private func lossy(_ text: String) -> String {
        guard lossyWrites > 0 else { return text }
        lossyWrites -= 1
        return String(text.dropLast())
    }
    private func record(_ call: FakeCall) { calls.append(call) }

    // MARK: AppDriver

    func snapshot() -> UINode? {
        snapshots += 1
        beforeSnapshot?(snapshots)
        guard hasWindow else { return nil }
        var w = window()
        if hiddenSnapshotsLeft > 0 {
            hiddenSnapshotsLeft -= 1
            w = w.removingAll { $0.role == "AXTextArea" }
        }
        w.cut = cutSnapshot(snapshots)
        return w
    }

    var isFrontmost: Bool { next(&frontmost) }
    func humanIdleSeconds() -> Double { next(&idle) }

    func restore() {
        record(.restore); defer { afterCall?(.restore) }
        isMinimized = false
        hiddenSnapshotsLeft = hideInputAfterRestore
        if app == .anti { restoredNotActivated = true }
    }

    func minimize() {
        record(.minimize); defer { afterCall?(.minimize) }
        isMinimized = true
    }

    func activateAndReturn() {
        record(.activateAndReturn); defer { afterCall?(.activateAndReturn) }
        restoredNotActivated = false
    }

    func setValue(_ text: String, at path: [Int]) -> Bool {
        record(.setValue(text)); defer { afterCall?(.setValue(text)) }
        guard isInput(path), !setValueFails else { return false }
        if !setValueIgnored { input = lossy(text) }
        return true
    }

    func focus(_ path: [Int]) -> Bool {
        record(.focus); defer { afterCall?(.focus) }
        focused = !focusFails && isInput(path)
        return focused && !menuOpen
    }

    func type(_ text: String) {
        record(.type(text)); defer { afterCall?(.type(text)) }
        clock += Double(text.count) * 0.016
        guard focused, !restoredNotActivated, !typeIgnored else { return }
        var typed = lossy(text)
        if typeDropsAstral { typed = String(String.UnicodeScalarView(typed.unicodeScalars.filter { $0.value <= 0xFFFF })) }
        guard let menu else { input += typed; return }
        for ch in typed {
            if menuOpen {
                switch menu {
                case .readsFocus:
                    if ch.isWhitespace { menuOpen = false }
                    input.append(ch)
                case .takesKeys:
                    menuQuery.append(ch)
                }
                continue
            }
            if menuTriggers.contains(ch), input.last.map({ $0.isWhitespace }) ?? true { menuOpen = true }
            input.append(ch)
        }
    }

    func backspace(_ count: Int) {
        record(.backspace(count)); defer { afterCall?(.backspace(count)) }
        guard focused, !backspaceIgnored else { return }
        for _ in 0..<max(0, count) {
            if menuOpen, menu == .takesKeys {
                if !menuQuery.isEmpty { menuQuery.removeLast(); continue }
            }
            guard let last = input.unicodeScalars.last else { break }
            input = String(String.UnicodeScalarView(input.unicodeScalars.dropLast()))
            if menuOpen, menuTriggers.contains(Character(last)) { menuOpen = false; menuQuery = "" }
        }
    }

    func dismissPopup() {
        record(.dismissPopup); defer { afterCall?(.dismissPopup) }
        menuOpen = false
        menuQuery = ""
    }

    /// Acts only while the box has the focus. Delete drops the last Character (an emoji with its skin tone is one).
    func pressKey(_ key: BoxKey) {
        record(.key(key)); defer { afterCall?(.key(key)) }
        guard focused, !keysIgnored else { return }
        switch key {
        case .delete:
            if !input.isEmpty { input.removeLast() }
        case .enter:
            guard enterSends, !input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
            turns.append((mine: true, paragraphs: input.components(separatedBy: "\n")))
            input = ""
        case .esc:
            if escClears { input = "" }
        }
    }

    func press(_ path: [Int]) -> Bool {
        record(.press); defer { afterCall?(.press) }
        guard isSend(path) else { return false }
        if pressAddsTurn { turns.append((mine: true, paragraphs: input.components(separatedBy: "\n"))) }
        if pressClearsBox { input = "" }
        return true
    }

    func now() -> TimeInterval { clock }

    func isFocused(_ path: [Int]) -> Bool { focused && !menuOpen && isInput(path) }

    func pause(_ seconds: Double) {
        clock += seconds
        pauses.append(seconds)
        onPause?(seconds)
    }
}
