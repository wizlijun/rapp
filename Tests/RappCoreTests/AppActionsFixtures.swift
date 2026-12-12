import XCTest
@testable import RappCore

// 三个 app 的假控件树。内容全是编的，只照结构搭。

typealias FakeTurn = (mine: Bool, paragraphs: [String])

private func text(_ value: String) -> UINode { UINode("AXStaticText", value: value) }
private func group(_ children: [UINode], name: String = "") -> UINode { UINode("AXGroup", name: name, children) }
private func button(_ name: String, _ children: [UINode] = []) -> UINode { UINode("AXButton", name: name, children) }
private func heading(_ name: String) -> UINode { UINode("AXHeading", name: name, [text(name)]) }
private func paragraphs(_ lines: [String]) -> [UINode] {
    lines.map { $0.hasPrefix("## ") ? heading(String($0.dropFirst(3))) : group([text($0)]) }
}

private func composer(label: String, input: String) -> [UINode] {
    var nodes = [UINode("AXTextArea", name: label, value: input)]
    if !input.allSatisfy(\.isWhitespace) { nodes.append(button("Send message")) }
    return nodes
}

func claudeWindow(title: String = "随便聊聊", turns: [FakeTurn], busy: Bool = false,
                  input: String = "") -> UINode {
    let list = turns.enumerated().map { index, turn in
        var children = [heading((turn.mine ? "You said: " : "Claude responded: ") + (turn.paragraphs.first ?? ""))]
        if !turn.mine { children.append(button("想了一会儿", [text("想了一会儿")])) }
        children += paragraphs(turn.paragraphs)
        children.append(UINode("AXToolbar", name: "Message actions", [text("9:41"), button("Copy")]))
        return group(children, name: "Message \(index + 1) of \(turns.count)")
    }
    var rest = composer(label: "Write your prompt to Claude", input: input)
    if busy { rest.append(button("Stop response")) }
    return UINode("AXWindow", name: "Claude", [heading("Claude"), heading(title), group(list)] + rest)
}

func antiWindow(title: String = "编出来的会话", turns: [FakeTurn], busy: Bool = false,
                input: String = "") -> UINode {
    var list: [UINode] = []
    for turn in turns {
        list.append(heading(turn.mine ? "You said" : "Agent said"))
        if turn.mine {
            list += paragraphs(turn.paragraphs)
            list += [text("9:41"), button("Copy")]
        } else {
            list.append(button("Worked for 27s", [text("Worked for 27s")]))
            list += paragraphs(turn.paragraphs)
            list.append(group([button("Copy"), text("9:42")], name: "Response actions"))
            list.append(group([text("反应区")]))
        }
    }
    // 干活时回复还没出来，我这句后面先挂着状态。
    if busy { list += [button("Undo to this point"), heading("Agent working"), text("Working")] }
    var rest = composer(label: "Message input", input: input)
    if busy { rest.append(button("Cancel (⌃C)")) }
    return UINode("AXWindow", name: title, [group(list)] + rest)
}

func grokWindow(bot: String = "test", turns: [FakeTurn], input: String = "") -> UINode {
    let list = turns.enumerated().map { index, turn in
        let who = turn.mine ? "You" : bot
        let stamp = turn.mine ? "9:4\(index % 10) PM" : "21:4\(index % 10):07"
        let body = group([group([text(who)])] + paragraphs(turn.paragraphs), name: "\(who) said")
        return group([body, group([button("Like"), text("反应区")], name: "Reactions")], name: "\(who) \(stamp)")
    }
    return UINode("AXWindow", name: "Grok Bot",
                  [heading(bot), group(list)] + composer(label: "Prompt", input: input))
}

/// 假执行器：拿假控件树当状态，记下对它做过什么。
final class FakeDriver: AppDriver {
    let app: String
    var title = "随便聊聊"
    var turns: [FakeTurn] = [(true, ["早"]), (false, ["早上好"])]
    var input = ""
    var inputLabel: String?
    var noWindow = false
    var isMinimized = false
    var appBusy = false
    /// app 自己还在出字（和 `appBusy` 的「有人在用」不是一回事）。
    var replying = false
    var idle: Double = 600
    var calls: [String] = []

    var writeIgnored = false
    var writeDropsEmoji = false
    /// 激活过才收得进字。
    var typeNeedsActivation = false
    var clearFails = false
    /// 按了发送：框空了，对话里没多出消息。
    var sendSwallows = false
    /// 按了发送：什么都没发生。
    var sendDead = false
    var titleAfterWrite: String?
    /// 写完以后人动了这个 app，框里多了他打的字。
    var humanTypesAfterWrite: String?
    private var activated = false
    /// 激活前打的字排着队，激活那一下才落进框里。
    var typingQueuedUntilActivation = false
    private var queued = ""
    var humanArrivesOnActivation = false
    /// 发送按钮改了名字。
    var sendRenamed = false
    /// 写完以后、按发送前核对之前，界面变一下。只用于 setValue 类的 app。
    var beforePress: (() -> Void)?

    init(_ app: String = "claude-desktop") {
        self.app = app
        if app == "antigravity-app" { title = "编出来的会话" }
        if app == "grok-bot" { title = "test" }
    }

    func window() -> UINode? {
        if noWindow { return nil }
        var window: UINode
        switch app {
        case "antigravity-app": window = antiWindow(title: title, turns: turns, busy: replying, input: input)
        case "grok-bot": window = grokWindow(bot: title, turns: turns, input: input)
        default: window = claudeWindow(title: title, turns: turns, busy: replying, input: input)
        }
        if let inputLabel {
            let at = window.children.firstIndex { $0.role == "AXTextArea" }!
            window.children[at].name = inputLabel
        }
        if sendRenamed, let at = window.children.firstIndex(where: { $0.name == "Send message" }) {
            window.children[at].name = "换了名字的按钮"
        }
        return window
    }

    private func role(at path: [Int]) -> String? {
        window().flatMap { node(at: path, in: $0) }?.role
    }

    func restore() { calls.append("restore"); isMinimized = false }
    func activateAndReturn() {
        calls.append("activate")
        activated = true
        if !queued.isEmpty { input = queued; queued = "" }
        if humanArrivesOnActivation { appBusy = true }
    }
    func humanUsingApp() -> Bool {
        if calls.contains("setValue"), let change = beforePress { beforePress = nil; change() }
        return appBusy
    }
    func humanIdleSeconds() -> Double { idle }
    /// 每次 `pause` 调一下：假时钟和「过一会儿界面变了」都挂在这里。
    var onPause: ((Double) -> Void)?
    func pause(_ seconds: Double) { onPause?(seconds) }

    private func write(_ text: String, at path: [Int]) {
        XCTAssertEqual(role(at: path), "AXTextArea")
        if typingQueuedUntilActivation, !activated { queued = text; return }
        if !writeIgnored, !typeNeedsActivation || activated {
            input = writeDropsEmoji ? String(text.unicodeScalars.filter { $0.value <= 0xFFFF }.map(Character.init)) : text
        }
        if let titleAfterWrite { title = titleAfterWrite }
        if let more = humanTypesAfterWrite { input += more; appBusy = true }
    }

    func setValue(_ text: String, at path: [Int]) { calls.append("setValue"); write(text, at: path) }
    func type(_ text: String, at path: [Int]) { calls.append("type"); write(text, at: path) }

    func press(at path: [Int]) {
        calls.append("press")
        XCTAssertEqual(window().flatMap { node(at: path, in: $0) }?.name, "Send message")
        if sendDead { return }
        if !sendSwallows { turns.append((true, input.split(separator: "\n").map(String.init))) }
        input = ""
    }

    func minimize() { calls.append("minimize"); isMinimized = true }

    func clear(at path: [Int]) {
        calls.append("clear")
        XCTAssertEqual(role(at: path), "AXTextArea")
        if !clearFails { input = "" }
    }
}
