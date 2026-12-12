import Foundation

public enum WriteMethod: String, Equatable { case setValue, type }

/// 当前对话的标题从哪里读。
public enum TitleRule: Equatable {
    case window, firstHeading
    /// 紧跟在这个名字的 AXHeading 后面的那个 AXHeading。
    case headingAfter(String)
}

/// 对话在控件树里怎么分轮。
public enum ReplyStyle: String, Equatable { case turns, headingSpans, stampedGroups }

/// 一个 app 的参数。步骤写在代码里，这里只有各家不一样的地方。
public struct AppProfile: Equatable {
    /// `name` 是界面上给人看的名字。
    public var id, name, bundleId, tested: String
    public var input, send: NodeSpec
    public var write: WriteMethod
    public var title: TitleRule
    public var multiline, bmpOnly: Bool
    public var reply: ReplyStyle
    public var busy: [NodeSpec]
    public var activateAfterRestore: Bool
    /// 还没开始的新对话叫什么；发出第一句后名字会变，回复就跟不住了。
    public var newChatTitles: [String]

    public init(id: String, name: String, bundleId: String, tested: String, input: NodeSpec, send: NodeSpec,
                write: WriteMethod, title: TitleRule, multiline: Bool, bmpOnly: Bool,
                reply: ReplyStyle, busy: [NodeSpec], activateAfterRestore: Bool, newChatTitles: [String] = []) {
        self.id = id; self.name = name; self.bundleId = bundleId; self.tested = tested; self.input = input
        self.send = send; self.write = write; self.title = title; self.multiline = multiline
        self.bmpOnly = bmpOnly; self.reply = reply; self.busy = busy
        self.activateAfterRestore = activateAfterRestore
        self.newChatTitles = newChatTitles
    }

    /// 是不是在说这个 app：`id`、`name` 或 `name` 的第一个词，不分大小写，不计空格和连字符。
    public func matches(_ query: String) -> Bool {
        func key(_ text: some StringProtocol) -> String {
            text.lowercased().filter { !$0.isWhitespace && $0 != "-" }
        }
        let wanted = key(query)
        let first = name.split(separator: " ").first.map { key($0) }
        return !wanted.isEmpty && (wanted == key(id) || wanted == key(name) || wanted == first)
    }

    /// app 还在忙：任一忙标志在。按角色认，正文里写着同样的字不算。
    public func isBusy(_ window: UINode) -> Bool {
        busy.contains { !findAll($0, in: window).isEmpty }
    }

    /// 这段话发不了的原因；能发返回 nil。
    public func refusal(for text: String) -> String? {
        if text.allSatisfy(\.isWhitespace) { return "没有要发的内容" }
        if !multiline, text.contains(where: \.isNewline) { return "这个应用只能发单行，去掉换行再发" }
        if bmpOnly, text.unicodeScalars.contains(where: { $0.value > 0xFFFF }) {
            return "这个应用打不进表情和生僻字，它们会丢掉，去掉再发"
        }
        return nil
    }

    public func conversationTitle(in window: UINode) -> String? {
        let found: String?
        switch title {
        case .window: found = window.name
        case .firstHeading: found = firstHeading(in: window) { _ in true }
        case .headingAfter(let marker):
            found = firstHeading(in: window) { $0?.role == "AXHeading" && $0?.name == marker }
        }
        return found?.isEmpty == false ? found : nil
    }
}

/// 按文档顺序找第一个前一个兄弟合条件的 AXHeading，返回它的名字。
private func firstHeading(in node: UINode, where previousFits: (UINode?) -> Bool) -> String? {
    var previous: UINode?
    for child in node.children {
        if child.role == "AXHeading", previousFits(previous) { return child.name }
        if let found = firstHeading(in: child, where: previousFits) { return found }
        previous = child
    }
    return nil
}

/// 当前对话的标题里含指定的那段字（不分大小写）。指定的是空白就不算。
public func titleMatches(_ current: String, chat: String) -> Bool {
    let wanted = chat.trimmingCharacters(in: .whitespacesAndNewlines)
    return !wanted.isEmpty && current.range(of: wanted, options: .caseInsensitive) != nil
}

/// 读回核对：按行比，每一行要一字不差；只有空行不计。
public func sameMessage(_ a: String, _ b: String) -> Bool {
    func lines(_ text: String) -> [String] {
        text.split(whereSeparator: \.isNewline)
            .filter { !$0.allSatisfy(\.isWhitespace) }
            .map(String.init)
    }
    return lines(a) == lines(b)
}

// MARK: - 读 app_actions.json

extension AppProfile {
    /// 顶层是 `{"version":1,"apps":[…]}`。任何一项读不出来就整个抛错。
    public static func decodeAll(_ data: Data) throws -> [AppProfile] {
        let root = try RuleValue.parse(data)
        guard let version = root["version"]?.numberValue else { throw RuleError.badJSON }
        guard version == 1 else { throw RuleError.unsupportedFormat(String(version)) }
        guard let apps = root["apps"]?.arrayValue else { throw RuleError.badJSON }
        return try apps.map(decode)
    }

    private static func decode(_ value: RuleValue) throws -> AppProfile {
        AppProfile(id: try string(value, "id"), name: try string(value, "name"),
                   bundleId: try string(value, "bundleId"),
                   tested: try string(value, "tested"),
                   input: try spec(value["input"]), send: try spec(value["send"]),
                   write: try need(WriteMethod(rawValue: string(value, "write"))),
                   title: try titleRule(value["title"]),
                   multiline: try need(value["multiline"]?.boolValue),
                   bmpOnly: try need(value["bmpOnly"]?.boolValue),
                   reply: try need(ReplyStyle(rawValue: string(value, "reply"))),
                   busy: try need(value["busy"]?.arrayValue).map(spec),
                   activateAfterRestore: try need(value["activateAfterRestore"]?.boolValue),
                   newChatTitles: try value["newChatTitles"].map(strings) ?? [])
    }

    private static func need<T>(_ value: T?) throws -> T {
        guard let value else { throw RuleError.badJSON }
        return value
    }

    private static func string(_ value: RuleValue?, _ key: String) throws -> String {
        try need(value?[key]?.stringValue)
    }

    private static func strings(_ value: RuleValue) throws -> [String] {
        try need(value.arrayValue).map { try need($0.stringValue) }
    }

    private static func spec(_ value: RuleValue?) throws -> NodeSpec {
        var prefix = false
        if let raw = value?["prefix"] { prefix = try need(raw.boolValue) }
        return NodeSpec(role: try string(value, "role"), text: try string(value, "text"), prefix: prefix)
    }

    private static func titleRule(_ value: RuleValue?) throws -> TitleRule {
        switch try string(value, "rule") {
        case "window": return .window
        case "firstHeading": return .firstHeading
        case "headingAfter": return .headingAfter(try string(value, "after"))
        default: throw RuleError.badJSON
        }
    }
}
