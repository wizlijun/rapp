import ApplicationServices
import Foundation
import RappCore

/// 读辅助功能的控件树。只用公开接口。

func axAttribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}

/// 字符串或数字的值；别的类型算没有。
private func axText(_ element: AXUIElement, _ name: String) -> String {
    let value = axAttribute(element, name)
    if let text = value as? String { return text }
    return (value as? NSNumber)?.stringValue ?? ""
}

private func axArea(_ element: AXUIElement) -> CGFloat {
    var size = CGSize.zero
    if let value = axAttribute(element, kAXSizeAttribute as String) {
        AXValueGetValue(value as! AXValue, .cgSize, &size)
    }
    return size.width * size.height
}

/// 主窗口可能是系统放的小条，或者主窗口最小化后轮到它，所以挑面积最大的。
func axMainWindow(_ app: AXUIElement) -> AXUIElement? {
    var candidates = (axAttribute(app, kAXWindowsAttribute as String) as? [AXUIElement]) ?? []
    if let main = axAttribute(app, kAXMainWindowAttribute as String) { candidates.append(main as! AXUIElement) }
    return candidates.max { axArea($0) < axArea($1) }
}

private let maxDepth = 80
private let maxNodes = 30000

/// 整个窗口的树，和同一次读到的「路径 → 元素」。超过上限的节点两边都没有，下标因此一直对得上。
func axTree(_ window: AXUIElement) -> (root: UINode, elements: [[Int]: AXUIElement]) {
    var elements: [[Int]: AXUIElement] = [:]
    var count = 0
    func read(_ element: AXUIElement, _ path: [Int]) -> UINode {
        count += 1
        elements[path] = element
        let description = axText(element, kAXDescriptionAttribute as String)
        var node = UINode(axText(element, kAXRoleAttribute as String),
                          name: description.isEmpty ? axText(element, kAXTitleAttribute as String) : description,
                          value: axText(element, kAXValueAttribute as String))
        guard path.count < maxDepth, count < maxNodes else { return node }
        let children = (axAttribute(element, kAXChildrenAttribute as String) as? [AXUIElement]) ?? []
        for child in children {
            if count >= maxNodes { break }
            node.children.append(read(child, path + [node.children.count]))
        }
        return node
    }
    let root = read(window, [])
    return (root, elements)
}
