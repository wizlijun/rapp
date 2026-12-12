import Foundation

/// One accessibility element as the host read it. \`name\` is AXDescription, else AXTitle.
public struct UINode: Equatable {
    public var role: String
    public var name: String
    public var value: String
    public var children: [UINode]
    /// The reader stopped early (too many elements, or too deep): parts of the window are missing, so nothing
    /// read from it may be trusted. Set on the root by the host's reader.
    public var cut = false

    public init(_ role: String, name: String = "", value: String = "", _ children: [UINode] = []) {
        self.role = role; self.name = name; self.value = value; self.children = children
    }
}

/// How to find an element: the role must be equal; the name or the value must equal \`text\`
/// (or start with it when \`prefix\`).
public struct NodeSpec: Equatable {
    public var role: String
    public var text: String
    public var prefix: Bool

    public init(role: String, text: String, prefix: Bool = false) {
        self.role = role; self.text = text; self.prefix = prefix
    }

    func matches(_ node: UINode) -> Bool {
        guard node.role == role else { return false }
        if prefix { return node.name.hasPrefix(text) || node.value.hasPrefix(text) }
        return node.name == text || node.value == text
    }
}

/// Paths (child indices from \`root\`) of every element that matches, in document order; the root is \`[]\`.
public func findAll(_ spec: NodeSpec, in root: UINode) -> [[Int]] {
    var out: [[Int]] = []
    func walk(_ n: UINode, _ path: [Int]) {
        if spec.matches(n) { out.append(path) }
        for (i, c) in n.children.enumerated() { walk(c, path + [i]) }
    }
    walk(root, [])
    return out
}

public func node(at path: [Int], in root: UINode) -> UINode? {
    var n = root
    for i in path {
        guard n.children.indices.contains(i) else { return nil }
        n = n.children[i]
    }
    return n
}

/// Controls and the input boxes: never part of what was said, whole subtree skipped.
private let skippedRoles: Set<String> = [
    "AXButton", "AXPopUpButton", "AXMenuButton", "AXCheckBox", "AXRadioButton",
    "AXToolbar", "AXImage", "AXTextArea", "AXTextField",
]
private let inlineRoles: Set<String> = ["AXStaticText", "AXListMarker", "AXLink"]

/// The text of an inline element, kept exactly as it is (spaces and indents included).
private func inlineText(_ n: UINode) -> String {
    if n.role == "AXLink" {
        let inner = lines(of: n.children).joined()
        return inner.isEmpty ? n.name : inner
    }
    return n.value.isEmpty ? n.name : n.value
}

/// Adjacent inline elements join into one line; each other element is a block of its own.
private func lines(of nodes: [UINode]) -> [String] {
    var out: [String] = []
    var run: String?
    func flush() { if let r = run { out.append(r); run = nil } }
    for n in nodes where !skippedRoles.contains(n.role) {
        if inlineRoles.contains(n.role) {
            run = (run ?? "") + inlineText(n)
        } else {
            flush()
            out += block(n)
        }
    }
    flush()
    return out
}

private func block(_ n: UINode) -> [String] {
    if n.role == "AXHeading" { return [headingText(n)] }
    return lines(of: n.children)
}

/// A heading's words: its name, else the text inside it. Never its value: every app read on 2026-12-12
/// puts the heading level ("1"…"6") there.
func headingText(_ h: UINode) -> String {
    isBlank(h.name) ? lines(of: h.children).joined(separator: "\n") : h.name
}

/// Paths of every element with this role, whatever its name or value, in document order; the root is `[]`.
func paths(ofRole role: String, in root: UINode) -> [[Int]] {
    var out: [[Int]] = []
    func walk(_ n: UINode, _ path: [Int]) {
        if n.role == role { out.append(path) }
        for (i, c) in n.children.enumerated() { walk(c, path + [i]) }
    }
    walk(root, [])
    return out
}

/// Nothing but blanks (or nothing at all).
func isBlank(_ s: String) -> Bool { s.allSatisfy(\.isWhitespace) }

/// The words a reader sees in \`nodes\`, one line per block; lines with only blanks are dropped.
public func readText(_ nodes: [UINode]) -> String {
    lines(of: nodes).flatMap { $0.components(separatedBy: "\n") }.filter { !isBlank($0) }.joined(separator: "\n")
}

/// Whether what is in the box is exactly what was meant to go: line by line, \`\r\n\` read as \`\n\`, lines
/// with only blanks ignored, everything else character for character.
public func sameMessage(_ written: String, _ wanted: String) -> Bool {
    func kept(_ s: String) -> [String] {
        s.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n").filter { !isBlank($0) }
    }
    return kept(written) == kept(wanted)
}

/// The conversation shown is the one named `chat`: whole names, case and surrounding blanks ignored. A window
/// title (`TitleRule.window`, like `rapp-probe - sotvault - Antigravity`) is compared only up to its first
/// " - ". A title the app cut short ("…" or "..." at the end) matches a name that starts with the part before
/// the dots (that part must not be empty). An empty `chat` matches nothing.
/// The conversation name as replies give it and as `titleMatches` compares it: for a window title the part before
/// the first " - " (the whole title when there is none, a trailing "..." or "…" kept), trimmed; other rules give the
/// name as read.
public func chatName(_ title: String, rule: TitleRule) -> String {
    guard rule == .window else { return title }
    var t = title.trimmingCharacters(in: .whitespacesAndNewlines)
    if let dash = t.range(of: " - ") { t = String(t[..<dash.lowerBound]).trimmingCharacters(in: .whitespacesAndNewlines) }
    return t
}

public func titleMatches(_ title: String, chat: String, rule: TitleRule) -> Bool {
    let c = chat.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !c.isEmpty else { return false }
    // A window title given whole (as older callers did) also matches.
    if rule == .window, title.trimmingCharacters(in: .whitespacesAndNewlines).caseInsensitiveCompare(c) == .orderedSame {
        return true
    }
    let t = chatName(title, rule: rule).trimmingCharacters(in: .whitespacesAndNewlines)
    for dots in ["...", "…"] where t.hasSuffix(dots) {
        let start = t.dropLast(dots.count).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !start.isEmpty else { return false }
        return c.lowercased().hasPrefix(start.lowercased())
    }
    return t.caseInsensitiveCompare(c) == .orderedSame
}
