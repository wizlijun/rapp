import Foundation

/// 控件树的一个节点。`name` 由调用方填：有 description 取 description，否则取 title。
public struct UINode: Equatable {
    public var role: String
    public var name: String
    public var value: String
    public var children: [UINode]

    public init(_ role: String, name: String = "", value: String = "", _ children: [UINode] = []) {
        self.role = role
        self.name = name
        self.value = value
        self.children = children
    }
}

/// 找节点的条件：角色（nil 是不限），加上 `name` 或 `value` 里的文字。
public struct NodeSpec: Equatable {
    public var role: String?
    public var text: String
    public var prefix: Bool

    public init(role: String? = nil, text: String, prefix: Bool = false) {
        self.role = role
        self.text = text
        self.prefix = prefix
    }

    fileprivate func matches(_ node: UINode) -> Bool {
        if let role, node.role != role { return false }
        return [node.name, node.value].contains { prefix ? $0.hasPrefix(text) : $0 == text }
    }
}

/// 所有匹配节点的路径（逐层的子节点下标，根是 []），按文档顺序。
public func findAll(_ spec: NodeSpec, in root: UINode) -> [[Int]] {
    var paths: [[Int]] = []
    func visit(_ node: UINode, _ path: [Int]) {
        if spec.matches(node) { paths.append(path) }
        for (index, child) in node.children.enumerated() { visit(child, path + [index]) }
    }
    visit(root, [])
    return paths
}

public func node(at path: [Int], in root: UINode) -> UINode? {
    var current = root
    for index in path {
        guard current.children.indices.contains(index) else { return nil }
        current = current.children[index]
    }
    return current
}

/// 按钮、工具栏这些不是正文，整棵跳过。
private let chromeRoles: Set<String> = ["AXButton", "AXPopUpButton", "AXCheckBox", "AXToolbar"]
private let inlineRoles: Set<String> = ["AXStaticText", "AXListMarker", "AXLink"]

/// 正文：行内文字直接相连，其余每块一行，空行丢掉。
public func plainText(_ nodes: [UINode]) -> String {
    textLines(nodes).joined(separator: "\n")
}

private func textLines(_ nodes: [UINode]) -> [String] {
    var lines: [String] = []
    var run = ""
    func flush() {
        if !run.allSatisfy(\.isWhitespace) { lines.append(run) }
        run = ""
    }
    for node in nodes {
        if inlineRoles.contains(node.role) {
            run += inlineText(node)
        } else {
            flush()
            if chromeRoles.contains(node.role) { continue }
            let inner = textLines(node.children)
            // 正文里的小节标题有时只有名字，没有子节点。
            if node.role == "AXHeading", inner.isEmpty, !node.name.isEmpty {
                lines.append(node.name)
            } else {
                lines += inner
            }
        }
    }
    flush()
    return lines
}

private func inlineText(_ node: UINode) -> String {
    if node.role == "AXLink" {
        let inner = textLines(node.children).joined()
        if !inner.isEmpty { return inner }
        return node.name.isEmpty ? node.value : node.name
    }
    return node.value.isEmpty ? node.name : node.value
}
