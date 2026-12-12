import Foundation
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
