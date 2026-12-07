import Foundation

/// Whether an audio process is 豆包输入法's (`/Library/Input Methods/DoubaoIme.app`, its helpers inside it too).
public func isDictationApp(bundle: String, path: String) -> Bool {
    "\(bundle) \(path)".lowercased().contains("doubao")
}

/// Which clipboard change is a dictation's result (dictation-clip design 2026-12-07 §3). 豆包 has nowhere to type on a
/// streamed picture, so it leaves what it heard on the clipboard. One recording is owed one change, while it runs or
/// within `window` seconds of its end; rapp's own writes and everything else on the clipboard are nobody's.
/// Pure: the runner feeds it ticks while rapp's window has the keys.
public struct DictationClip {
    public enum Event: Equatable {
        case started(Int), stopped
        /// The clipboard holds what recording `id` is owed: read it, then say `taken` or `refused`.
        case ready(Int)
        /// Nothing came in time.
        case expired(Int)
    }

    /// How long after a recording its text may come (豆包 tidies long ones first).
    public static let window: TimeInterval = 10
    /// A change is clear, then write: how long a board without text is looked at again.
    public static let settle: TimeInterval = 0.5

    private var recording = false
    /// The recording going on was already there when rapp came to the front: another app's.
    private var foreign = false
    private var owed: [Int] = []
    private var lastID = 0
    private var endedAt: TimeInterval?
    private var count = 0
    private var changedAt: TimeInterval?

    public init() {}

    /// A text is still to come: keep ticking.
    public var waiting: Bool { !owed.isEmpty }

    /// rapp's window got the keys: what is on the clipboard, and a recording under way, are not for it.
    public mutating func resume(recording: Bool, count: Int) {
        self = DictationClip(after: lastID, recording: recording, count: count)
    }

    private init(after id: Int, recording: Bool, count: Int) {
        lastID = id
        self.recording = recording
        foreign = recording
        self.count = count
    }

    /// `own` is the change count of rapp's own last write.
    public mutating func tick(at now: TimeInterval, recording on: Bool, count new: Int, own: Int) -> [Event] {
        var events: [Event] = []
        if on != recording {
            recording = on
            if on {
                // A change seen together with the start is older than the recording.
                if owed.isEmpty { count = new }
                lastID += 1
                owed.append(lastID)
                endedAt = nil
                events.append(.started(lastID))
            } else if foreign {
                foreign = false
            } else {
                endedAt = now
                events.append(.stopped)
            }
        }
        if new != count {
            count = new
            changedAt = owed.isEmpty || new == own ? nil : now
        }
        if let id = owed.first, changedAt != nil {
            events.append(.ready(id))
        } else if let endedAt, now - endedAt > Self.window {
            events += owed.map { .expired($0) }
            owed = []
            self.endedAt = nil
        }
        return events
    }

    /// The text was read: this recording is owed nothing more (豆包 putting the old clipboard back is not a text).
    public mutating func taken() {
        if !owed.isEmpty { owed.removeFirst() }
        changedAt = nil
    }

    /// The board has no text. `final`: it will not get one (an image, a password); else looked at again for `settle`.
    public mutating func refused(at now: TimeInterval, final: Bool) {
        if final || now - (changedAt ?? now) > Self.settle { changedAt = nil }
    }
}
