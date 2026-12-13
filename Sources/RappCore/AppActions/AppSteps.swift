import Foundation

// The steps `send`, `clear`, `key` and `peek` share: read the window whole, recognize the conversation, find the
// one input box, restore a minimized window, read the box back, see a message show in the conversation. Also what
// counts as words the Host left in the box, and the keys that may be pressed.

/// The only keys `rapp app key` may press: Delete (one character back), Return and Esc.
public enum BoxKey: String, Equatable { case delete, enter, esc }

/// The Host's words as the service wrote them down: the conversation they were left in and the words.
public struct LeftText: Equatable {
    /// The comparable part of the conversation name (`profile.chatName`).
    public var title: String
    public var text: String

    public init(title: String, text: String) { self.title = title; self.text = text }
}

/// The box in the last whole read: the Host's words (what it held), empty, or someone else's words.
public enum BoxEnd: Equatable { case mine(String), empty, other }

/// The words in a box for comparing: `\r\n` read as `\n`, line breaks at the end dropped.
public func boxWords(_ s: String) -> String {
    var w = s.replacingOccurrences(of: "\r\n", with: "\n")
    while w.hasSuffix("\n") { w.removeLast() }
    return w
}

/// The box holds exactly the words the Host left, in the conversation it left them in. An empty box never does.
public func isHostText(_ box: String, title: String, left: LeftText?) -> Bool {
    guard let left, left.title == title else { return false }
    let words = boxWords(box)
    return !words.isEmpty && words == boxWords(left.text)
}

/// How `clearHostText` ended: the box is empty (`cleared`), and the box in the last whole read (`end`, judged
/// against the words it started with; `value` the raw box; both nil when that read was cut short or found no
/// box). `stop`: why it stopped before the box was empty, when it was not just a round that removed nothing.
struct HostClear: Equatable {
    enum Stop: Equatable {
        /// The focus would not go into the box (not even after one Esc): no Delete was pressed.
        case noFocus
        /// Someone came into the app between two rounds.
        case person
        /// The window showed another conversation between two rounds.
        case otherChat
    }
    var cleared: Bool
    var end: BoxEnd?
    var value: String?
    var stop: Stop?
    /// false: no Delete was pressed because the focus would not go into the box.
    var focused: Bool { stop != .noFocus }
}

/// Clears the words in `box` (read just now; the caller has made sure they may be cleared and nobody is using the
/// app). A `setValue` app gets an empty value, then the box is read every 0.7 s, at most 5 times, until it is blank.
/// A `type` app gets Deletes, one per Unicode scalar of `boxWords`, in at most 3 rounds. Keys go to whatever holds
/// the focus, so each round sets the focus and reads it back first; when that fails, one Esc closes a completion
/// menu that may hold it (Antigravity's "/" menu) and the focus is set once more; still not focused, nothing is
/// pressed. After the Deletes the box is read every 0.7 s, at most 5 times, until it is blank or shorter; a round
/// that removed nothing ends it. Every later round asks again: nobody came into the app, the window still shows
/// the same conversation, and what is left is still ours (`stillOurs`, given the box's words and the window;
/// by default: all or the start of the words it started with).
func clearHostText(_ box: AppSteps.Box, steps: AppSteps,
                   stillOurs: ((String, UINode) -> Bool)? = nil) -> HostClear {
    let d = steps.d
    let had = boxWords(box.value)
    func endOf(_ value: String) -> BoxEnd {
        let left = boxWords(value)
        if isBlank(value) || left.isEmpty { return .empty }
        return Array(had.unicodeScalars).starts(with: left.unicodeScalars) ? .mine(value) : .other
    }
    func seen(_ b: AppSteps.Box?, _ stop: HostClear.Stop? = nil) -> HostClear {
        guard let b else { return HostClear(cleared: false, end: nil, value: nil, stop: stop) }
        let e = endOf(b.value)
        return HostClear(cleared: e == .empty, end: e, value: b.value, stop: e == .empty ? nil : stop)
    }
    func ours(_ value: String, _ window: UINode) -> Bool {
        if let stillOurs { return stillOurs(value, window) }
        return endOf(value) != .other
    }
    func count(_ b: AppSteps.Box) -> Int { boxWords(b.value).unicodeScalars.count }
    /// Up to 5 reads, 0.7 s apart, until the box is blank or (`from`) holds fewer characters; the last read and
    /// whether it got shorter.
    func settle(from n: Int?) -> (box: AppSteps.Box?, shorter: Bool) {
        var last: AppSteps.Box?
        for _ in 0..<5 {
            d.pause(0.7)
            last = steps.readBox()
            guard let b = last else { continue }
            if isBlank(b.value) { return (b, false) }
            if let n, count(b) < n { return (b, true) }
        }
        return (last, false)
    }

    if steps.profile.write == .setValue {
        _ = d.setValue("", at: box.path)
        return seen(settle(from: nil).box)
    }
    var b = box
    var escaped = false
    for round in 0..<3 {
        if round > 0 {
            if humanUsingApp(d) { return seen(steps.readBox(), .person) }
            guard case .window(let w) = steps.look(), let now = steps.box(in: w) else { return seen(nil) }
            if case .other = steps.checkChat(in: w) { return seen(now, .otherChat) }
            if count(now) == 0 || isBlank(now.value) { return seen(now) }
            guard ours(now.value, w) else { return seen(now) }
            b = now
        }
        if count(b) == 0 || isBlank(b.value) { return seen(b) }
        if !d.focus(b.path) {
            guard !escaped else { return seen(b) }
            escaped = true
            d.dismissPopup()
            guard case .window(let w) = steps.look(), let again = steps.box(in: w) else { return seen(nil) }
            if count(again) == 0 || isBlank(again.value) { return seen(again) }
            guard ours(again.value, w) else { return seen(again) }
            b = again
            guard d.focus(b.path) else { return seen(b, round == 0 ? .noFocus : nil) }
        }
        let n = count(b)
        d.backspace(n)
        let (now, shorter) = settle(from: n)
        guard shorter, let now else { return seen(now) }
        b = now
    }
    return seen(b)
}

/// What the steps say to a person (Chinese, plain words).
enum Words {
    static let personInApp = "有人正在用这个应用，先不动它"
    static let personNearby = "有人刚在用这台电脑，先不动窗口"
    static let personBeforePress = "有人正在用这个应用，没有按发送。要发的字还留在输入框里"
    static let personWhileTyping = "打字的时候有人动了这台电脑，停下没打完。已经打进去的那部分还留在输入框里"
    static let unsentWords = "输入框里有没发出去的字"
    static let keysLost = "打字途中输入框没了焦点，字也不进输入框了，停下没打完"
    static let clearedMine = "。打进去的字已经清掉，输入框和发之前一样"
    static let leftoverStuck = "输入框里是上次没打完的这句话，没能清掉，没有打字"
    static let newChat = "这是还没开始的新对话，发出第一句后名字会变。先在里面发一句，再用改后的名字"
    static let cut = "窗口里的内容太多，没读全，没法核实，先不动手"
}

/// One app window, read and checked step by step for the conversation named `chat`.
final class AppSteps {
    /// A read of the window: whole, none (no window), or cut short by the reader (never acted on).
    enum Look { case window(UINode), none, cut }

    /// The one input box in a read of the window, and the send buttons beside it.
    struct Box {
        var path: [Int]
        /// The words in it, read the way the profile's `box` says.
        var value: String
        var sends: [[Int]]
    }

    enum ChatCheck { case same(String), other(String) }

    /// After `restoreIfMinimized`: it was not minimized; restored (the last whole read, nil when none came);
    /// someone used the device within the last minute (nothing done); restored but the last read was cut short.
    enum Restore { case notMinimized, restored(UINode?), person, cut }

    let profile: AppProfile
    let chat: String
    let d: AppDriver
    /// The last read of the window was cut short.
    private(set) var lastReadCut = false

    init(profile: AppProfile, chat: String, d: AppDriver) {
        self.profile = profile; self.chat = chat; self.d = d
    }

    /// A fresh read of the window; remembers whether it was cut short.
    func look() -> Look {
        guard let w = d.snapshot() else { lastReadCut = false; return .none }
        lastReadCut = w.cut
        return w.cut ? .cut : .window(w)
    }

    /// The conversation shown: the one asked for (its name), or why not.
    func checkChat(in window: UINode) -> ChatCheck {
        guard let title = profile.conversationTitle(in: window) else { return .other("读不到现在打开的是哪个对话") }
        if profile.isNewChat(title) { return .other(Words.newChat) }
        let name = profile.chatName(title)
        if !titleMatches(title, chat: chat, rule: profile.title) {
            return .other("现在打开的是「\(name)」，不是「\(chat)」。对话名要写全；名字被截断显示的，写全名或写出显示的那段都行")
        }
        return .same(name)
    }

    func box(in window: UINode) -> Box? {
        let inputs = findAll(profile.input, in: window)
        guard inputs.count == 1, let n = node(at: inputs[0], in: window) else { return nil }
        return Box(path: inputs[0], value: profile.boxText(n), sends: findAll(profile.send, in: window))
    }

    /// The box in a fresh, whole read; nil when there is none or the read was cut short.
    func readBox() -> Box? {
        guard case .window(let w) = look() else { return nil }
        return box(in: w)
    }

    /// Minimized: restore only when nobody has used the device for a minute, then read once a second, at most 5
    /// times, until there is exactly one input box.
    func restoreIfMinimized() -> Restore {
        guard d.isMinimized else { return .notMinimized }
        if d.humanIdleSeconds() < humanWindowSeconds { return .person }
        d.restore()
        var window: UINode?
        var cut = false
        waiting: for _ in 0..<5 {
            d.pause(1)
            switch look() {
            case .window(let w):
                window = w
                cut = false
                if findAll(profile.input, in: w).count == 1 { break waiting }
            case .cut: cut = true
            case .none: break
            }
        }
        return cut ? .cut : .restored(window)
    }

    /// The window now shows `text` as sent. Apps keep only the latest turns in the tree (Claude drops the oldest
    /// ones), so counting turns is not enough. When the last turn of mine already read the same before the press,
    /// a new one must show: more turns of mine, or what follows the last one changed in another way than an
    /// earlier reply going on growing.
    func shows(_ text: String, now: [Turn], before: [Turn]) -> Bool {
        guard lastMineIs(text, now) else { return false }
        guard lastMineIs(text, before) else { return true }
        if now.filter(\.mine).count > before.filter(\.mine).count { return true }
        let was = afterLastMine(before), shown = afterLastMine(now)
        return was != shown && !onlyGrew(was, shown)
    }

    private func lastMineIs(_ text: String, _ all: [Turn]) -> Bool {
        guard let mine = all.last(where: \.mine) else { return false }
        return replyAfter(text, in: [mine]) != .messageMissing
    }

    /// The turns after the last turn of mine (all of them when there is none).
    private func afterLastMine(_ all: [Turn]) -> [Turn] {
        guard let at = all.lastIndex(where: \.mine) else { return all }
        return Array(all[(at + 1)...])
    }

    /// `new` is `old` with replies grown longer or more replies added after it, and nothing else.
    private func onlyGrew(_ old: [Turn], _ new: [Turn]) -> Bool {
        old.count <= new.count && zip(old, new).allSatisfy { $0.mine == $1.mine && $1.text.hasPrefix($0.text) }
    }
}
