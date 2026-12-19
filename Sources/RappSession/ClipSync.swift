// The clipboard between this device and one remote machine (SF-261212-04). rApp changes a clipboard only for what a
// person does: a copy made there comes here while its window is in use, and this device's text goes there when the
// person pastes there and this device holds the later copy. Whoever copied last is what a paste gives.
// The same rules: gui/lib/embed/clip_sync.dart (the reference), rust/client-core/src/clip_sync.rs.
import Foundation
import RappCore

/// The most text carried either way, in UTF-8 bytes (the host sends no more).
public let clipTextLimit = 1 << 20

/// Modifier bits as the wire carries them (macOS flags).
public let clipShift: UInt64 = 1 << 17, clipControl: UInt64 = 1 << 18, clipOption: UInt64 = 1 << 19,
    clipCommand: UInt64 = 1 << 20
private let clipMods = clipShift | clipControl | clipOption | clipCommand

/// Mac key codes.
private let keyX: UInt16 = 7, keyC: UInt16 = 8, keyV: UInt16 = 9, keyInsert: UInt16 = 114

/// How the remote machine reads the wire's keys.
public enum ClipKeys: String, Equatable, CaseIterable {
    /// A Mac: ⌘ is the shortcut key.
    case mac
    /// Linux: ⌘ arrives as its Ctrl (⌃ as Super); ⇧Insert pastes too.
    case linux
    /// Windows: ⌘ and ⌃ both arrive as its Ctrl; ⇧Insert pastes too.
    case windows
}

/// ⌘ (or ⌃ on Windows) and no ⌥: the remote's Ctrl, not AltGr.
private func primary(_ mods: UInt64, _ keys: ClipKeys) -> Bool {
    mods & clipOption == 0
        && (keys == .windows ? mods & (clipCommand | clipControl) != 0 : mods & (clipCommand | clipControl) == clipCommand)
}

/// A copy there: ⌘C / ⌘X, with or without ⇧ (a Linux terminal's copy); ⌃ as well on Windows.
public func isCopyChord(_ code: UInt16, _ mods: UInt64, _ keys: ClipKeys) -> Bool {
    (code == keyC || code == keyX) && primary(mods, keys)
}

/// Any paste there: ⌘V with or without ⇧ (a terminal's paste, paste and match style), ⌃V on Windows, ⇧Insert outside
/// a Mac. On a Mac ⌥⇧⌘V is paste and match style too.
public func isPasteChord(_ code: UInt16, _ mods: UInt64, _ keys: ClipKeys) -> Bool {
    if code == keyInsert { return keys != .mac && mods & clipMods == clipShift }
    if code != keyV { return false }
    if keys == .mac { return mods & (clipCommand | clipControl) == clipCommand }
    return primary(mods, keys)
}

/// The paste an older host does itself with `paste` (write, its own ⌘V or Ctrl+V, then the old clipboard back).
public func isPlainPaste(_ code: UInt16, _ mods: UInt64, _ keys: ClipKeys) -> Bool {
    code == keyV && (mods & clipMods == clipCommand || (keys == .windows && mods & clipMods == clipControl))
}

/// What to do here about a change of the remote's clipboard.
public enum RemoteCopyStep: Equatable {
    /// Not the person's copy: nothing here changes.
    case ignore
    /// The person's copy: put its text on this clipboard.
    case write
    /// The person's copy, but nothing to write (an image, files, a password not sent): this clipboard stays.
    case keep
    /// The person's copy, text over `clipTextLimit`: this clipboard stays; say so.
    case tooLong
}

/// What a paste there needs. Dart's PasteKey / PastePush / PasteRead / PasteRefuse.
public enum PastePlan: Equatable, CustomStringConvertible {
    /// PasteKey: the paste key as it is: the remote already holds the last copy.
    case key
    /// PastePush: put the text on the remote's clipboard, then the paste key.
    case push(String)
    /// PasteRead: read this device's clipboard, then ask `ClipSync.withLocal`.
    case read
    /// PasteRefuse: no paste; the reason, for the person.
    case refuse(String)

    public var description: String {
        switch self {
        case .key: return "PasteKey"
        case let .push(text): return "PastePush(\(text.count))"
        case .read: return "PasteRead"
        case let .refuse(why): return "PasteRefuse(\(why))"
        }
    }
}

public var pasteSecretWhy: String { L10n.pasteSecret }
public var pasteTooLongWhy: String { L10n.pasteTooLong }
public var pasteNotTextWhy: String { L10n.pasteNotText }
public var copyTooLongWhy: String { L10n.copyTooLong }

/// One remote machine's side of the clipboard, seen from this device. Stamps (`LocalPasteboard.stamp`) change
/// whenever this device's clipboard does: its change count; nil when unknown, which counts as changed. Time only
/// settles what happens around switching windows.
///
/// Threading: every member takes one lock, so any thread may call it. The runner calls `setActive` on main; the
/// sessions call the rest on their queues: `copyKey` from the screen the key went to, the copy and paste steps on
/// the carrier's queue (`EmbeddedSession`), which is what keeps a paste behind a copy still being written here.
public final class ClipSync {
    /// A change that arrives this soon after the window became active happened before it.
    public static let settleMs = 500
    /// After a copy key there, a paste this soon is that copy's, even before the remote's change arrives.
    public static let answerMs = 1500
    /// Copy, then leave at once: the remote's change may arrive this late.
    public static let lateMs = 1000

    /// What the remote's clipboard holds that a person put there: the last copy made there, or this device's text
    /// pasted there. `stamp`: this device's clipboard stamp right after; while it is the same, nothing was copied
    /// here since. `waiting`: the copy is still being written here, so its stamp is not known yet. `stale`: a
    /// program changed the remote's clipboard since.
    private struct Held {
        let text: String?
        var stamp: Int?
        var waiting: Bool
        var stale = false
    }

    private let now: () -> Int
    private let lock = NSLock()
    private var activeAt: Int?, leftAt: Int?, copyAt: Int?
    private var held: Held?
    private var ticket = 0

    /// `nowMs`: a monotonic clock in milliseconds; tests pass their own.
    public init(nowMs: (() -> Int)? = nil) {
        now = nowMs ?? { Int(ProcessInfo.processInfo.systemUptime * 1000) }
    }

    private func locked<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }

    /// The window of this machine is the one in use (in front, and this app in front).
    public var active: Bool { locked { activeAt != nil } }

    public func setActive(_ on: Bool) {
        locked {
            guard on != (activeAt != nil) else { return }
            if on {
                activeAt = now()
            } else {
                activeAt = nil
                leftAt = now()
            }
        }
    }

    /// A copy key went there.
    public func copyKey() { locked { copyAt = now() } }

    /// The remote's clipboard changed: `text` when it is text (`truncated`: the host cut it), nil for anything else.
    /// With `.write`, `.keep` and `.tooLong`, `settled` must follow with the ticket.
    @discardableResult
    public func remoteCopy(text: String?, truncated: Bool = false) -> (step: RemoteCopyStep, ticket: Int) {
        locked {
            let t = now()
            let person: Bool
            if let since = activeAt {
                person = t - since >= Self.settleMs || (copyAt.map { $0 >= since } ?? false)
            } else if let left = leftAt, let copy = copyAt {
                person = copy <= left && left - copy <= Self.lateMs && t - left <= Self.lateMs
            } else {
                person = false
            }
            copyAt = nil
            guard person else {
                held?.stale = true
                return (.ignore, ticket)
            }
            let nonEmpty = text.map { !$0.isEmpty } ?? false
            let fits = nonEmpty && !truncated && text!.utf8.count <= clipTextLimit
            held = Held(text: fits ? text : nil, waiting: true)
            ticket += 1
            return (fits ? .write : nonEmpty ? .tooLong : .keep, ticket)
        }
    }

    /// This device's clipboard stamp once the copy of `ticket` was dealt with (written here, or left alone).
    public func settled(_ ticket: Int, stamp: Int?) {
        locked {
            guard ticket == self.ticket, held?.waiting == true else { return }
            held?.stamp = stamp
            held?.waiting = false
        }
    }

    /// A paste key there. `stamp`: this device's clipboard stamp now.
    public func plan(stamp: Int?) -> PastePlan {
        locked {
            let t = now()
            // Copied there a moment ago and pasting there now: the remote's change is still on its way.
            if let copy = copyAt, let since = activeAt, copy >= since, t - copy < Self.answerMs { return .key }
            if let h = held, !h.waiting, let stamp, h.stamp == stamp {
                if !h.stale { return .key }
                // A program replaced it there since; the person's text is put back.
                return h.text.map { .push($0) } ?? .key
            }
            return .read
        }
    }

    /// After `.read`: this device's clipboard holds `text` (nil without any), `other` content that is not text,
    /// and is `concealed` (a password manager's).
    public func withLocal(text: String?, other: Bool = false, concealed: Bool = false) -> PastePlan {
        locked {
            if concealed { return .refuse(pasteSecretWhy) }
            if let text, !text.isEmpty {
                if text.utf8.count > clipTextLimit { return .refuse(pasteTooLongWhy) }
                if let h = held, !h.waiting, !h.stale, h.text == text { return .key }
                return .push(text)
            }
            if other { return .refuse(pasteNotTextWhy) }
            return .key
        }
    }

    /// `text` was put on the remote's clipboard and stays there; this device's stamp was `stamp`.
    public func pushed(_ text: String, stamp: Int?) {
        locked {
            held = Held(text: text, stamp: stamp, waiting: false)
            copyAt = nil
        }
    }
}
