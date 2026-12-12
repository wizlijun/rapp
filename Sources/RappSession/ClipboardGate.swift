import Foundation

/// The clipboard between this device and a remote session (SF-261212-04): rApp changes a clipboard only for something a
/// person did. A copy made in the remote comes here only while its window is being used; this device's text goes there
/// only when the person presses paste in it. `gui/lib/embed/clipboard_gate.dart` is the same rules.
/// Thread-safe: the screens of one machine share the main screen's gate.
public final class ClipboardGate {
    public enum ClipAction: Equatable { case write, tooLong, none }
    /// `key`: send the paste key alone. `push`: put this device's text there, then paste. The others send nothing.
    public enum PasteStep: Equatable { case key, push, secret, tooLong }

    /// A change that arrives this soon after activation was made before it (queued), unless a copy key was pressed since.
    static let settle: TimeInterval = 0.5
    /// How long the answer to a copy key is waited for: a paste meanwhile is the remote's own.
    static let answer: TimeInterval = 1.5
    /// Copy, then leave at once: the answer may arrive this long after leaving.
    static let late: TimeInterval = 1
    /// The most text either way (the host announces no more).
    public static let textLimit = 1 << 20

    public static let clipTooLongText = "复制的内容太长（超过 1 MB），没有拿过来"
    public static let pasteTooLongText = "这段太长（超过 1 MB），没有粘过去"
    public static let pasteSecretText = "这是密码类内容，没有粘过去"

    private static let command: UInt64 = 1 << 20
    private static let control: UInt64 = 1 << 18
    private static let modifiers: UInt64 = (1 << 17) | (1 << 18) | (1 << 19) | (1 << 20)

    /// ⌘C / ⌘X as the wire carries them. `ctrlToo`: the machine takes ⌃ as ⌘ (Windows).
    public static func isCopyKey(_ code: UInt16, _ flags: UInt64, ctrlToo: Bool = false) -> Bool {
        (code == 8 || code == 7) && flags & (ctrlToo ? command | control : command) != 0
    }

    /// ⌘V as the wire carries it: command and nothing else; ⌃V as well with `ctrlToo`.
    public static func isPasteKey(_ code: UInt16, _ flags: UInt64, ctrlToo: Bool = false) -> Bool {
        code == 9 && (flags & modifiers == command || ctrlToo && flags & modifiers == control)
    }

    private let now: () -> TimeInterval
    private let lock = NSLock()
    private var activeAt: TimeInterval?
    private var leftAt: TimeInterval?
    private var copyAt: TimeInterval?
    /// This device's change count when that copy key went.
    private var copyMark: Int?
    private var syncedMark: Int?

    /// The copy made in the remote, the last one the person made there. `text`: nil when it is not plain text (an
    /// image, a password that was not sent). `mark`: this device's clipboard change count once that copy had been
    /// dealt with: while it is the same, the remote's copy is the later one. `gone`: a program changed the remote's
    /// clipboard since.
    private struct Remote {
        var text: String?
        var mark: Int?
        var gone = false
    }
    private var remote: Remote?

    public init(now: @escaping () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }) { self.now = now }

    private func locked<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }

    public var active: Bool { locked { activeAt != nil } }

    private var ctrlToo = false

    /// The machine takes ⌃ as ⌘ (Windows): ⌃C, ⌃X and ⌃V count like the ⌘ ones.
    public var takesControl: Bool {
        get { locked { ctrlToo } }
        set { locked { ctrlToo = newValue } }
    }

    public func setActive(_ on: Bool) {
        locked {
            guard on != (activeAt != nil) else { return }
            if on {
                activeAt = now()
                copyAt = nil
            } else {
                activeAt = nil
                leftAt = now()
            }
        }
    }

    /// A key sent to the remote: C (8) or X (7) with command is a copy. `mark`: this device's change count now.
    public func key(_ code: UInt16, _ flags: UInt64, mark: Int? = nil) {
        locked {
            guard Self.isCopyKey(code, flags, ctrlToo: ctrlToo) else { return }
            copyAt = now()
            copyMark = mark
        }
    }

    /// The remote clipboard changed. `text`: nil when it is not plain text. After the person's copy, `mark` follows.
    public func clip(_ text: String?, truncated: Bool = false) -> ClipAction {
        locked {
            let t = now()
            let human: Bool
            if let since = activeAt {
                human = copyAt.map { $0 >= since } == true || t - since >= Self.settle
            } else if let copy = copyAt, let left = leftAt {
                human = copy <= left && left - copy <= Self.late && t - left <= Self.late
            } else {
                human = false
            }
            copyAt = nil
            syncedMark = nil
            guard human else {
                remote?.gone = true
                return .none
            }
            remote = Remote(text: truncated ? nil : text)
            if truncated { return .tooLong }
            return text == nil ? .none : .write
        }
    }

    /// This device's change count after the remote's copy was dealt with: written here, or not. Nothing after a change
    /// that was not the person's.
    public func mark(_ count: Int) {
        locked {
            guard remote?.gone == false, remote?.mark == nil else { return }
            remote?.mark = count
        }
    }

    private func unchanged(_ mark: Int?) -> Bool { mark != nil && mark == remote?.mark }

    private func wants(_ mark: Int?) -> Bool {
        if let copy = copyAt, now() - copy < Self.answer, copyMark == nil || mark == copyMark { return false }
        guard unchanged(mark) else { return true }
        // Nothing copied here since. A text that the remote no longer holds is put back from here.
        return remote?.gone == true && remote?.text != nil
    }

    /// Whether a paste needs this device's clipboard at all: not while the remote's own copy is the last one. Asked
    /// first, so iOS shows its paste prompt only when the content is wanted.
    public func readsLocal(_ mark: Int? = nil) -> Bool { locked { wants(mark) } }

    /// `text`: this device's clipboard as plain text, nil when it holds something else or nothing. `mark`: its change
    /// count now.
    public func paste(_ text: String?, concealed: Bool = false, mark: Int? = nil) -> PasteStep {
        locked {
            if unchanged(mark), !(remote?.gone == true && remote?.text != nil) { return .key }
            if concealed { return .secret }
            guard let text, !text.isEmpty else { return .key }
            if let remote, !remote.gone, remote.text == text { return .key }
            return text.utf8.count > Self.textLimit ? .tooLong : .push
        }
    }

    /// A right click in the remote may paste from its menu: whether to look at this device's clipboard for it. Not
    /// again for what was already given, and not while the remote's own copy is the last one.
    public func wantsSync(_ mark: Int) -> Bool { locked { mark != syncedMark && wants(mark) } }

    /// This device's text (at change count `mark`) was written to the remote's clipboard.
    public func synced(_ mark: Int) { locked { syncedMark = mark } }
}
