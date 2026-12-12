import Foundation

/// Where waiting for a reply stands after one look at the window.
public enum WatchState: Equatable {
    /// Not there yet: no reply, the app is busy, the reply is still changing, the name cannot be read, or the
    /// read of the window was cut short.
    case running
    /// The app shows no busy sign and the reply stayed the same for three counted reads.
    case done(String)
    /// For an app with no busy sign: the reply has not changed for 10 seconds.
    case received(String)
    /// The window shows another conversation (its name).
    case otherChat(String)
    /// A turn of mine that was not this message came after it.
    case foreign
}

/// Watches one conversation for the reply to `sent`; call `observe` with each fresh read of the window.
public struct ReplyWatch {
    /// Reads at least this far apart count towards `done`.
    static let countGap: TimeInterval = 1.5
    /// Counted reads with the same text that make `done`.
    static let countToDone = 3
    /// Seconds without a change that make `received` for an app with no busy sign.
    static let quietToReceive: TimeInterval = 10

    private let profile: AppProfile
    private let sent: String
    private let chat: String
    private var text: String?
    private var count = 0
    private var since: TimeInterval = 0

    public init(profile: AppProfile, sent: String, chat: String) {
        self.profile = profile; self.sent = sent; self.chat = chat
    }

    private mutating func reset() {
        text = nil; count = 0; since = 0
    }

    public mutating func observe(_ window: UINode, at time: TimeInterval) -> WatchState {
        // A read cut short may miss the busy sign or part of the reply: it never counts.
        guard !window.cut else { reset(); return .running }
        guard let title = profile.conversationTitle(in: window) else { reset(); return .running }
        guard titleMatches(title, chat: chat, rule: profile.title) else { reset(); return .otherChat(profile.chatName(title)) }
        let reply: String
        switch replyAfter(sent, in: turns(window, profile: profile)) {
        case .foreign: return .foreign
        case .messageMissing, .noReply: reset(); return .running
        case .reply(let r): reply = r
        }
        if profile.busy.isEmpty {
            // `since`: when the text last changed.
            if reply != text { text = reply; since = time }
            return time - since >= Self.quietToReceive ? .received(reply) : .running
        }
        if profile.isBusy(window) { reset(); return .running }
        // `since`: when the last read was counted.
        if reply != text {
            text = reply; count = 1; since = time
        } else if time - since >= Self.countGap {
            count += 1; since = time
        }
        return count >= Self.countToDone ? .done(reply) : .running
    }
}
