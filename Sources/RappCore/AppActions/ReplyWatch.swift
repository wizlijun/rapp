import Foundation

/// 本次发话的回复现在到哪一步了。
public enum WaitState: Equatable {
    case running
    /// 回复完整了。
    case done(String)
    /// 收到了字，但这个 app 看不出说完没有。
    case received(String)
    /// 本次发的话后面又有人发了话。
    case foreignMessage
    /// 现在开着的是另一条对话，带它的名字。
    case otherChat(String)
}

/// 一次次读控件树，判断回复说完没有。超时由调用方管。
public struct ReplyWatch {
    private static let quietReads = 3
    private static let readInterval: TimeInterval = 1.5
    private static let receivedAfter: TimeInterval = 10

    private let profile: AppProfile
    private let sent: String
    private let chat: String
    private var text = ""
    /// 这段正文第一次读到、最后一次算数的时刻，和算数的次数。
    private var since: TimeInterval = 0
    private var counted: TimeInterval = 0
    private var reads = 0

    /// `chat` 传 `SendOutcome.sent` 带回来的对话名。
    public init(profile: AppProfile, sent: String, chat: String) {
        self.profile = profile
        self.sent = sent
        self.chat = chat
    }

    public mutating func observe(_ window: UINode, now: TimeInterval) -> WaitState {
        // 别的对话里可能有一样的话，先认准对话。
        guard let title = profile.conversationTitle(in: window) else { return restart() }
        if !titleMatches(title, chat: chat) {
            reads = 0
            return .otherChat(title)
        }
        let reply: String
        switch replyAfter(sent, in: turns(window, profile: profile)) {
        case .reply(let found): reply = found
        case .foreignMessage: return .foreignMessage
        case .messageMissing, .noReply: return restart()
        }
        // 忙标志按角色认，正文里写着同样的字不算。
        if profile.busy.contains(where: { !findAll($0, in: window).isEmpty }) { return restart() }

        if reads == 0 || reply != text {
            text = reply
            since = now
            counted = now
            reads = 1
        } else if now - counted >= Self.readInterval {
            counted = now
            reads += 1
        }
        // 没有忙标志的 app 只能说收到了，永远不说说完了。
        if profile.busy.isEmpty {
            return now - since >= Self.receivedAfter ? .received(reply) : .running
        }
        return reads >= Self.quietReads ? .done(reply) : .running
    }

    private mutating func restart() -> WaitState {
        reads = 0
        return .running
    }
}
