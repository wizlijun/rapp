import ApplicationServices
import Foundation
import RappCore

/// Reads one app's accessibility tree into `UINode`s (plan 2026-12-12-rapp-app-commands-a-exec) and keeps,
/// for the last read, the element at each path, so a step acts on the element it saw. Reads only; the one thing
/// it sets is `AXManualAccessibility`, which Electron apps need before they build their tree.
final class AppAX {
    static let maxDepth = 80
    static let maxNodes = 30_000

    let app: AXUIElement
    private var prepared = false
    /// Path (child indices from the window, as in `UINode.children`) to element, from the last `snapshot()`.
    private var elements: [[Int]: AXUIElement] = [:]

    init(pid: pid_t) {
        app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, 1)
    }

    /// The element at `path` in the last snapshot; nil when that snapshot had none there.
    func element(at path: [Int]) -> AXUIElement? { elements[path] }

    /// The window with the largest area among `AXWindows` and `AXMainWindow` (a minimized Claude adds a very
    /// small one); nil: no window.
    func largestWindow() -> AXUIElement? {
        prepare()
        var windows = elementsAttribute(app, kAXWindowsAttribute)
        if let main = elementAttribute(app, kAXMainWindowAttribute) { windows.append(main) }
        guard let window = windows.max(by: { area($0) < area($1) }) else { return nil }
        AXUIElementSetMessagingTimeout(window, 1)
        return window
    }

    /// The largest window as a tree, at most `maxDepth` deep and `maxNodes` nodes; nil: no window. When either
    /// limit left elements out, the root is marked `cut` and nothing read from it is trusted.
    func snapshot() -> UINode? {
        guard let window = largestWindow() else {
            elements = [:]
            return nil
        }
        var table: [[Int]: AXUIElement] = [:]
        var count = 0
        var cut = false
        func read(_ e: AXUIElement, _ path: [Int]) -> UINode {
            count += 1
            table[path] = e
            let a = attributes(e)
            var children: [UINode] = []
            if path.count < Self.maxDepth {
                for (i, child) in a.children.enumerated() {
                    guard count < Self.maxNodes else { cut = true; break }
                    children.append(read(child, path + [i]))
                }
            } else if !a.children.isEmpty {
                cut = true
            }
            return UINode(a.role, name: a.name, value: a.value, children)
        }
        var root = read(window, [])
        root.cut = cut
        elements = table
        return root
    }

    /// Electron apps build their tree only after this is set; the first read waits 0.3 s for it.
    private func prepare() {
        guard !prepared else { return }
        prepared = true
        AXUIElementSetAttributeValue(app, "AXManualAccessibility" as CFString, kCFBooleanTrue)
        Thread.sleep(forTimeInterval: 0.3)
    }

    private static let names = [kAXRoleAttribute, kAXDescriptionAttribute, kAXTitleAttribute, kAXValueAttribute,
                                kAXChildrenAttribute] as [CFString]

    /// One call for the five attributes. The name is AXDescription, else AXTitle; the value only a string or
    /// a number.
    private func attributes(_ e: AXUIElement) -> (role: String, name: String, value: String, children: [AXUIElement]) {
        var raw: CFArray?
        guard AXUIElementCopyMultipleAttributeValues(e, Self.names as CFArray, [], &raw) == .success,
              let values = raw as? [AnyObject], values.count == Self.names.count else { return ("", "", "", []) }
        let role = values[0] as? String ?? ""
        let description = values[1] as? String ?? ""
        let name = description.isEmpty ? values[2] as? String ?? "" : description
        let value: String
        if let s = values[3] as? String {
            value = s
        } else if let n = values[3] as? NSNumber {
            value = n.stringValue
        } else {
            value = ""
        }
        let children = (values[4] as? [AnyObject] ?? []).compactMap(asElement)
        return (role, name, value, children)
    }
}

/// `v` when it is an accessibility element.
func asElement(_ v: AnyObject) -> AXUIElement? {
    CFGetTypeID(v) == AXUIElementGetTypeID() ? (v as! AXUIElement) : nil
}

func elementAttribute(_ e: AXUIElement, _ name: String) -> AXUIElement? {
    var v: CFTypeRef?
    guard AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success, let v else { return nil }
    return asElement(v)
}

func elementsAttribute(_ e: AXUIElement, _ name: String) -> [AXUIElement] {
    var v: CFTypeRef?
    guard AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success, let list = v as? [AnyObject] else { return [] }
    return list.compactMap(asElement)
}

func boolAttribute(_ e: AXUIElement, _ name: String) -> Bool? {
    var v: CFTypeRef?
    guard AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success else { return nil }
    return (v as? NSNumber)?.boolValue
}

/// Width times height; 0 when either cannot be read.
private func area(_ e: AXUIElement) -> CGFloat {
    var v: CFTypeRef?
    var size = CGSize.zero
    guard AXUIElementCopyAttributeValue(e, kAXSizeAttribute as CFString, &v) == .success, let v,
          CFGetTypeID(v) == AXValueGetTypeID(), AXValueGetValue(v as! AXValue, .cgSize, &size) else { return 0 }
    return size.width * size.height
}
