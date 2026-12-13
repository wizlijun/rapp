import ApplicationServices
import RappCore

/// Whether a press at a point lands on a menu's 「粘贴」 (SF-261212-06): the accessibility element there (the same
/// hit test as `InputInjector`'s top-window check), or one of up to 3 of its ancestors, is an enabled AXMenuItem
/// whose title `MenuPaste.isPasteTitle` accepts. Anything unsure (no element, no title, a slow app) is "not paste".
enum PasteMenuItem {
    /// How long one accessibility call may take; a busy app answers "not paste".
    private static let timeout: Float = 0.15
    /// Ancestors looked at above the element hit.
    private static let climb = 3

    /// `point`: global points, top-left origin (where the press is posted).
    static func at(_ point: CGPoint) -> Bool {
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, timeout)
        var hit: AXUIElement?
        guard AXUIElementCopyElementAtPosition(system, Float(point.x), Float(point.y), &hit) == .success,
              var element = hit else { return false }
        for level in 0...climb {
            AXUIElementSetMessagingTimeout(element, timeout)
            if string(element, kAXRoleAttribute) == (kAXMenuItemRole as String) {
                guard bool(element, kAXEnabledAttribute) == true, let title = string(element, kAXTitleAttribute) else {
                    return false
                }
                return MenuPaste.isPasteTitle(title)
            }
            guard level < climb, let parent = value(element, kAXParentAttribute),
                  CFGetTypeID(parent) == AXUIElementGetTypeID() else { return false }
            element = parent as! AXUIElement
        }
        return false
    }

    private static func value(_ element: AXUIElement, _ attribute: String) -> CFTypeRef? {
        var out: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, attribute as CFString, &out) == .success else { return nil }
        return out
    }

    private static func string(_ element: AXUIElement, _ attribute: String) -> String? {
        value(element, attribute) as? String
    }

    private static func bool(_ element: AXUIElement, _ attribute: String) -> Bool? {
        (value(element, attribute) as? NSNumber)?.boolValue
    }
}
