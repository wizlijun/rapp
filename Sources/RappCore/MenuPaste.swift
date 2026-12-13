import Foundation

/// The remote right-click menu's 「粘贴」 (SF-261212-06): pasting there gives this device's latest copy, as ⌘V does.
/// A right press does not paste, so it writes nothing: the client sends the text (`clipHold`) just before the right
/// press that opens the menu, the host keeps it in memory, and writes it to the clipboard only right before a left
/// press that lands on a menu item it recognises as paste. The same rules: rust/host-core (`menu_paste`).
public enum MenuPaste {
    /// A held text older than this at the left press is not written.
    public static let holdSeconds: TimeInterval = 10
    /// The most UTF-8 bytes held; more is dropped (the client sends less than this).
    public static let maxHoldBytes = 60_000

    /// Paste menu titles after `normalize`; compared whole.
    /// "Paste Item" / 「粘贴项目」 (Finder pasting files), "Paste Style" and 「粘贴选定内容」 are not in it.
    public static let titles: Set<String> = [
        "paste", "paste and match style", "paste and match format", "paste and go", "paste and search",
        "paste as plain text",
        "粘贴", "粘贴并匹配样式", "粘贴并前往", "粘贴并搜索", "粘贴为纯文本", "貼上", "貼り付け", "ペースト", "붙여넣기",
    ]

    /// A menu title as compared with `titles`:
    /// 1. cut at a tab (a Windows menu's shortcut text); 2. trim white space; 3. drop trailing "…" or "..." again and
    /// again; 4. drop a trailing access key in brackets: optional white space, "(", optional "&", one ASCII letter or
    /// digit, ")"; 5. drop every other "&"; 6. trim white space and lowercase.
    /// White space is Unicode White_Space (Swift's `Character.isWhitespace`, Rust's `char::is_whitespace`).
    public static func normalize(_ title: String) -> String {
        var s = Substring(title)
        if let tab = s.firstIndex(of: "\t") { s = s[..<tab] }
        s = trimmed(s)
        while true {
            if s.hasSuffix("…") {
                s = s.dropLast()
            } else if s.hasSuffix("...") {
                s = s.dropLast(3)
            } else {
                break
            }
        }
        s = droppingAccessKey(s)
        let noAmp = String(s.filter { $0 != "&" })
        return String(trimmed(Substring(noAmp))).lowercased()
    }

    public static func isPasteTitle(_ title: String) -> Bool { titles.contains(normalize(title)) }

    private static func trimmed(_ s: Substring) -> Substring {
        var s = s
        while let first = s.first, first.isWhitespace { s = s.dropFirst() }
        while let last = s.last, last.isWhitespace { s = s.dropLast() }
        return s
    }

    /// `s` without a trailing "(P)" / "(&P)" and the white space before it.
    private static func droppingAccessKey(_ s: Substring) -> Substring {
        let chars = Array(s.unicodeScalars)
        guard chars.count >= 3, chars[chars.count - 1] == ")" else { return s }
        let key = chars[chars.count - 2]
        guard key.isASCII, key.properties.isAlphabetic || ("0"..."9").contains(key) else { return s }
        var open = chars.count - 3
        if chars[open] == "&" {
            guard open >= 1 else { return s }
            open -= 1
        }
        guard chars[open] == "(" else { return s }
        var rest = Substring(String(String.UnicodeScalarView(chars[..<open])))
        while let last = rest.last, last.isWhitespace { rest = rest.dropLast() }
        return rest
    }
}

/// The host's side of the menu paste: what it holds and when it writes. Pure; the caller supplies the clock
/// (seconds, monotonic) and tells it about every `clipHold`, mouse press and key press of the session.
///
/// ```
/// clipHold(text): empty, over maxHoldBytes, or no clipboard in this session -> nothing held; else held, not armed
/// mouse down: nothing held -> nothing
///             right, not armed -> armed (the press that opens the menu)
///             anything else -> nothing held any more; a left press on a paste item while armed and within
///             holdSeconds -> write the text first (then inject the press)
/// key down, session end: nothing held
/// ```
public struct MenuPasteHold {
    private var hold: (text: String, at: TimeInterval, armed: Bool)?

    public init() {}

    /// Whether a text is held now (tests and logs).
    public var holding: Bool { hold != nil }
    /// Whether the held text's right press went (the menu is open).
    public var armed: Bool { hold?.armed ?? false }

    /// A `clipHold`. `hasClipboard`: this session has the clipboard (not another screen, attached).
    public mutating func received(_ text: String, hasClipboard: Bool, now: TimeInterval) {
        if text.isEmpty || text.utf8.count > MenuPaste.maxHoldBytes || !hasClipboard {
            hold = nil
        } else {
            hold = (text, now, false)
        }
    }

    /// A mouse press about to be injected. Returns the text to write to the clipboard before injecting it, or nil.
    /// `isPasteItem` is asked only when it decides: a left press, armed, in time.
    public mutating func mouseDown(_ button: MouseButton, now: TimeInterval, isPasteItem: () -> Bool) -> String? {
        guard let h = hold else { return nil }
        if button == .right && !h.armed {
            hold?.armed = true
            return nil
        }
        hold = nil
        guard button == .left, h.armed, now - h.at <= MenuPaste.holdSeconds, isPasteItem() else { return nil }
        return h.text
    }

    /// Any key press (Esc closing the menu, arrows and Return choosing in it: not recognised in the first version).
    public mutating func keyDown() { hold = nil }

    /// The session ended.
    public mutating func end() { hold = nil }
}
