import Foundation

/// How the message gets into the input box: set the value at once, or type it key by key.
public enum WriteMethod: String { case setValue, type }

/// Where the current conversation's name is read.
public enum TitleRule: Equatable {
    /// The window's own title.
    case window
    /// The first heading in the window.
    case firstHeading
    /// The heading right after (next sibling of) the heading with this name.
    case headingAfter(String)
}

/// Where the words in the input box are read: its value, or the text of its children (Antigravity's value
/// goes stale on 2.40.0 while its children follow what is really in the box; checked 2026-12-13).
public enum BoxRead: String { case value, children }

/// How the window lays out turns (cut by the turn reader).
public enum TurnStyle: String { case messageGroups, headingSpans, stampedGroups }

public enum AppProfileError: Error, Equatable {
    case bad(String)
}

/// One app's parameters for the fixed send / wait / read steps (spec 0.1, §6.3). The steps are code;
/// \`gui/assets/app_actions.json\` holds only these values.
public struct AppProfile: Equatable {
    public var id, name, bundleId, tested: String
    public var input, send: NodeSpec
    public var write: WriteMethod
    public var box: BoxRead
    public var title: TitleRule
    public var turns: TurnStyle
    public var multiline, bmpOnly, activateAfterRestore, confirmEach: Bool
    public var busy: [NodeSpec]
    public var newChatTitles: [String]

    /// \`{"version":1,"apps":[…]}\`. A missing field, a wrong type, an unknown value or another version throws.
    public static func decodeAll(_ data: Data) throws -> [AppProfile] {
        let root: RuleValue
        do { root = try RuleValue.parse(data) } catch { throw AppProfileError.bad("not a JSON object") }
        guard let version = root["version"]?.numberValue, version == 1 else { throw AppProfileError.bad("version must be 1") }
        guard let apps = root["apps"]?.arrayValue else { throw AppProfileError.bad("apps must be an array") }
        let all = try apps.enumerated().map { try decode($0.element, at: "apps[\($0.offset)]") }
        var seen = Set<String>()
        for p in all where !seen.insert(p.id).inserted { throw AppProfileError.bad("id \(p.id) is listed twice") }
        return all
    }

    private static func decode(_ v: RuleValue, at place: String) throws -> AppProfile {
        guard v.objectValue != nil else { throw AppProfileError.bad("\(place) is not an object") }
        func fail(_ key: String, _ what: String) -> AppProfileError { .bad("\(place).\(key): \(what)") }
        func string(_ key: String) throws -> String {
            guard let s = v[key]?.stringValue else { throw fail(key, "must be a string") }
            return s
        }
        func nonEmpty(_ key: String) throws -> String {
            let s = try string(key)
            guard nonBlank(s) != nil else { throw fail(key, "must not be empty") }
            return s
        }
        func bool(_ key: String, default d: Bool? = nil) throws -> Bool {
            guard let raw = v[key] else {
                if let d { return d }
                throw fail(key, "missing")
            }
            guard let b = raw.boolValue else { throw fail(key, "must be true or false") }
            return b
        }
        func spec(_ raw: RuleValue?, _ key: String) throws -> NodeSpec {
            guard let raw, raw.objectValue != nil,
                  let role = raw["role"]?.stringValue, let text = raw["text"]?.stringValue,
                  nonBlank(role) != nil, nonBlank(text) != nil
            else { throw fail(key, "needs non-empty role and text strings") }
            var prefix = false
            if let p = raw["prefix"] {
                guard let b = p.boolValue else { throw fail(key, "prefix must be true or false") }
                prefix = b
            }
            return NodeSpec(role: role, text: text, prefix: prefix)
        }
        func title() throws -> TitleRule {
            guard let o = v["title"]?.objectValue, o.count == 1, let (k, val) = o.first else {
                throw fail("title", "must be one of {\"window\":true}, {\"firstHeading\":true}, {\"headingAfter\":\"…\"}")
            }
            switch k {
            case "window" where val.boolValue == true: return .window
            case "firstHeading" where val.boolValue == true: return .firstHeading
            case "headingAfter":
                if let s = val.stringValue { return .headingAfter(s) }
            default: break
            }
            throw fail("title", "unknown form")
        }
        guard let write = WriteMethod(rawValue: try string("write")) else { throw fail("write", "unknown value") }
        guard let turns = TurnStyle(rawValue: try string("turns")) else { throw fail("turns", "unknown value") }
        guard let box = BoxRead(rawValue: try string("box")) else { throw fail("box", "unknown value") }
        guard let busyRaw = v["busy"]?.arrayValue else { throw fail("busy", "must be an array") }
        var newChatTitles: [String] = []
        if let raw = v["newChatTitles"] {
            guard let a = raw.arrayValue else { throw fail("newChatTitles", "must be an array") }
            newChatTitles = try a.map {
                guard let s = $0.stringValue else { throw fail("newChatTitles", "must hold strings") }
                return s
            }
        }
        return AppProfile(
            id: try nonEmpty("id"), name: try string("name"), bundleId: try string("bundleId"), tested: try string("tested"),
            input: try spec(v["input"], "input"), send: try spec(v["send"], "send"),
            write: write, box: box, title: try title(), turns: turns,
            multiline: try bool("multiline"), bmpOnly: try bool("bmpOnly"),
            activateAfterRestore: try bool("activateAfterRestore"), confirmEach: try bool("confirmEach", default: false),
            busy: try busyRaw.map { try spec($0, "busy") }, newChatTitles: newChatTitles)
    }

    private static func folded(_ s: String) -> String {
        s.lowercased().filter { $0 != " " && $0 != "-" }
    }

    /// The query names this app: its id, its name, or the first word of its name (spaces, hyphens and case ignored).
    public func matches(_ query: String) -> Bool {
        let q = Self.folded(query)
        guard !q.isEmpty else { return false }
        let firstWord = name.split(separator: " ").first.map(String.init) ?? ""
        return [id, name, firstWord].contains { Self.folded($0) == q }
    }

    /// Why this text cannot be sent to this app, in plain words; nil when it can.
    public func refusal(for text: String) -> String? {
        if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return "要发的话是空的，没东西可发" }
        if !multiline, text.unicodeScalars.contains(where: { $0 == "\n" || $0 == "\r" }) {
            return "这个应用只能发单行，去掉换行再发"
        }
        if bmpOnly, text.unicodeScalars.contains(where: { $0.value > 0xFFFF }) {
            return "这个应用打不进表情和生僻字，会丢字，去掉再发"
        }
        return nil
    }

    /// The name of the conversation now shown in \`window\`, or nil when it cannot be read.
    public func conversationTitle(in window: UINode) -> String? {
        switch title {
        case .window:
            return window.name.isEmpty ? nil : window.name
        case .firstHeading:
            guard let path = paths(ofRole: "AXHeading", in: window).first,
                  let h = node(at: path, in: window) else { return nil }
            return nonBlank(headingText(h))
        case .headingAfter(let label):
            for path in paths(ofRole: "AXHeading", in: window) where !path.isEmpty {
                guard let h = node(at: path, in: window), headingText(h) == label,
                      let next = node(at: path.dropLast() + [path.last! + 1], in: window),
                      next.role == "AXHeading", let t = nonBlank(headingText(next))
                else { continue }
                return t
            }
            return nil
        }
    }

    /// The conversation name as replies give it and as matching compares it (see `chatName(_:rule:)`).
    public func chatName(_ shown: String) -> String { RappCore.chatName(shown, rule: title) }

    /// The words in the input box `input` (the element `input` finds), read the way `box` says.
    public func boxText(_ input: UINode) -> String {
        switch box {
        case .value: return input.value
        case .children: return readText(input.children)
        }
    }

    /// Any busy sign is in the window (role must match, so the same words in the text do not count).
    public func isBusy(_ window: UINode) -> Bool {
        busy.contains { !findAll($0, in: window).isEmpty }
    }

    /// The title is one of this app's names for a conversation not started yet (case ignored).
    public func isNewChat(_ title: String) -> Bool {
        let t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        return newChatTitles.contains { $0.caseInsensitiveCompare(t) == .orderedSame }
    }
}

private func nonBlank(_ s: String) -> String? {
    s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : s
}
