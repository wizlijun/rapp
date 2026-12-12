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
    private static let modifiers: UInt64 = (1 << 17) | (1 << 18) | (1 << 19) | (1 << 20)

    /// ⌘V as the wire carries it: command and nothing else.
    public static func isPasteKey(_ code: UInt16, _ flags: UInt64) -> Bool { code == 9 && flags & modifiers == command }

    private let now: () -> TimeInterval
    private let lock = NSLock()
    private var activeAt: TimeInterval?
    private var leftAt: TimeInterval?
    private var copyAt: TimeInterval?
    /// The copy made in the remote during this use of its window; `.some(nil)`: not plain text.
    private var remote: String??

    public init(now: @escaping () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }) { self.now = now }

    private func locked<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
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
            remote = nil
        }
    }

    /// rApp put something on this device's clipboard at the person's request (a history entry).
    public func localWrote() { locked { remote = nil } }

    /// A key sent to the remote: C (8) or X (7) with command is a copy.
    public func key(_ code: UInt16, _ flags: UInt64) {
        guard code == 8 || code == 7, flags & Self.command != 0 else { return }
        locked { copyAt = now() }
    }

    /// The remote clipboard changed. `text`: nil when it is not plain text.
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
            guard human else {
                remote = nil
                return .none
            }
            remote = .some(truncated ? nil : text)
            if truncated { return .tooLong }
            return text == nil ? .none : .write
        }
    }

    /// Whether a paste needs this device's clipboard at all: not while the remote's own copy is the last one. Asked
    /// first, so iOS shows its paste prompt only when the content is wanted.
    public func readsLocal() -> Bool {
        locked {
            if let copy = copyAt, now() - copy < Self.answer { return false }
            if case .some(.none) = remote { return false }
            return true
        }
    }

    /// `text`: this device's clipboard as plain text, nil when it holds something else or nothing.
    public func paste(_ text: String?, concealed: Bool = false) -> PasteStep {
        locked {
            if concealed { return .secret }
            guard let text, !text.isEmpty else { return .key }
            if case let .some(.some(theirs)) = remote, theirs == text { return .key }
            return text.utf8.count > Self.textLimit ? .tooLong : .push
        }
    }
}
