import Foundation

/// What `performSend` needs from the app it writes into. The real one reads and acts through the macOS
/// accessibility API; the tests use a fake. Paths are child indices from the window `snapshot()` returned.
public protocol AppDriver: AnyObject {
    /// The window with the largest area; read even while minimized (it may be incomplete then); nil: no window.
    func snapshot() -> UINode?
    var isMinimized: Bool { get }
    /// The target app is the frontmost app.
    var isFrontmost: Bool { get }
    /// Seconds since a person last used this device (keys posted to an app do not count).
    func humanIdleSeconds() -> Double
    func restore()
    func minimize()
    /// Activates the target, then brings the app that was in front back to the front.
    func activateAndReturn()
    func setValue(_ text: String, at path: [Int]) -> Bool
    /// Puts the focus there and reads it back; false: nothing may be typed.
    func focus(_ path: [Int]) -> Bool
    /// Types into the focused element; a line break goes as Shift+Return.
    func type(_ text: String)
    func backspace(_ count: Int)
    /// One Escape to the app: closes a completion menu the box opened (Antigravity's "/" menu), which can hold
    /// the focus.
    func dismissPopup()
    func press(_ path: [Int]) -> Bool
    func pause(_ seconds: Double)
    /// A monotonic clock, in seconds.
    func now() -> TimeInterval
    /// The element at `path` in the last `snapshot()` has the keyboard focus (read now, nothing is set).
    func isFocused(_ path: [Int]) -> Bool
}

/// The only words a check may end with.
public enum CheckResult: String {
    case verified = "已核实", unverifiable = "无法核实", noEffect = "疑似没生效", partial = "部分生效", rejected = "被拒绝"

    /// The same word for programs: `verified`, `unverifiable`, `noEffect`, `partial` or `rejected`.
    public var key: String {
        switch self {
        case .verified: return "verified"
        case .unverifiable: return "unverifiable"
        case .noEffect: return "noEffect"
        case .partial: return "partial"
        case .rejected: return "rejected"
        }
    }
}

/// The step a send stopped at.
public enum SendStep: String { case text, window, input, chat, write, send }

public enum SendOutcome: Equatable {
    /// Sent and seen in the conversation (its name).
    case sent(title: String)
    /// Someone is using the app or the device, or the box holds words not sent yet (the reason, in Chinese).
    /// `leftOurText`: words this send wrote are still in the box (it stopped without clearing, a person is there).
    case humanBusy(String, leftOurText: Bool = false)
    case appBusy
    /// Stopped at a step before Send was pressed.
    case failed(SendStep, CheckResult, String)
    /// Send was pressed once and the message did not show as expected: what happened is unknown. Never send again.
    case unconfirmed(CheckResult, String)
}

/// Someone touched the device less than this many seconds ago: they are using it.
public let humanWindowSeconds: Double = 60

/// Someone is using the target app: it is in front and the device was used within the last minute.
public func humanUsingApp(_ d: AppDriver) -> Bool {
    d.isFrontmost && d.humanIdleSeconds() < humanWindowSeconds
}

/// Characters typed at a time; before each piece the typing checks that nobody touched the Mac and that the box
/// still has the focus.
let typingChunkLength = 16

/// Seconds and tries to let posted keys arrive before reading the box to see whether they landed.
let keysSettleSeconds = 0.3
let keysSettleTries = 3

/// The pieces `text` is typed in: `typingChunkLength` characters each (a line break, also `\r\n`, is one).
func typingChunks(_ text: String) -> [String] {
    let all = Array(text)
    return stride(from: 0, to: all.count, by: typingChunkLength).map {
        String(all[$0..<min($0 + typingChunkLength, all.count)])
    }
}

/// Writes `text` into the conversation named `chat` and presses send once. Every step reads the window
/// again; any check that does not hold stops it. Only words it wrote itself are ever cleared.
public func performSend(_ text: String, chat: String, profile: AppProfile, driver: AppDriver) -> SendOutcome {
    SendRun(text: text, chat: chat, profile: profile, d: driver).run()
}

private enum Words {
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

/// The one input box in a read of the window, and the send buttons beside it.
private struct Box {
    var path: [Int]
    /// The words in it, read the way the profile's `box` says.
    var value: String
    var sends: [[Int]]
}

/// After trying to clear: the box is empty, still has words, or cannot be read.
private enum Cleared { case empty, left, unreadable }

/// After writing: the box holds exactly the message and there is one send button, the words are right but
/// there is not exactly one button, the words are wrong (or cannot be read), or the window read was cut short.
private enum Readback { case ok, noButton, wrong, cut }

/// A read of the window: whole, none (no window), or cut short by the reader (never acted on).
private enum Look { case window(UINode), none, cut }

private final class SendRun {
    let text: String
    let chat: String
    let profile: AppProfile
    let d: AppDriver
    /// The last read of the window was cut short.
    private var lastReadCut = false
    /// When typing first began (`d.now()`); nil before.
    private var typingStart: TimeInterval?

    init(text: String, chat: String, profile: AppProfile, d: AppDriver) {
        self.text = text; self.chat = chat; self.profile = profile; self.d = d
    }

    func run() -> SendOutcome {
        // 1. The text itself.
        if let why = profile.refusal(for: text) { return .failed(.text, .rejected, why) }

        // 2. A whole window, nobody using the app.
        var window: UINode
        switch look() {
        case .none: return .failed(.window, .rejected, "找不到这个应用的窗口")
        case .cut: return .failed(.window, .unverifiable, Words.cut)
        case .window(let w): window = w
        }
        if humanUsingApp(d) { return .humanBusy(Words.personInApp) }

        // 3. Minimized: restore only when nobody has used the device for a minute, then wait for the box.
        var restored = false
        if d.isMinimized {
            if d.humanIdleSeconds() < humanWindowSeconds { return .humanBusy(Words.personNearby) }
            d.restore()
            restored = true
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
            if cut { return .failed(.input, .unverifiable, Words.cut) }
        }

        // 4. Exactly one input box.
        let inputs = findAll(profile.input, in: window)
        guard inputs.count == 1 else {
            return .failed(.input, .rejected, inputs.isEmpty ? "找不到输入框" : "输入框不止一个，不知道该写哪个")
        }

        // 5. The right conversation.
        if case .other(let why) = checkChat(in: window) { return .failed(.chat, .rejected, why) }

        // 6. The app is not busy.
        if profile.isBusy(window) { return .appBusy }

        // 7. The box is empty: words in it are someone's, not sent yet. Unless they are the start of this very
        // message (a send before stopped half way and could not clear): those are cleared and typed again.
        guard let first = box(in: window) else { return .humanBusy(Words.unsentWords) }
        var activated = false
        if !isBlank(first.value) {
            guard profile.write == .type, isLeftover(first.value) else { return .humanBusy(Words.unsentWords) }
            if restored && profile.activateAfterRestore {
                if d.humanIdleSeconds() < humanWindowSeconds { return .humanBusy(Words.personNearby) }
                d.activateAndReturn()
                activated = true
            }
            let cleared = clearMine()
            if cleared != .empty {
                if humanUsingApp(d) { return .humanBusy(Words.personInApp, leftOurText: true) }
                return fail(.write, Words.leftoverStuck, cleared)
            }
        }

        // 8. Write.
        switch profile.write {
        case .setValue:
            if !d.setValue(text, at: inputs[0]) { return clearAndFail(.write, "写不进输入框") }
        case .type:
            if restored && profile.activateAfterRestore && !activated {
                if d.humanIdleSeconds() < humanWindowSeconds { return .humanBusy(Words.personNearby) }
                d.activateAndReturn()
            }
            if let stop = typeIn() { return stop }
        }

        // 9. Read it back; a typed message that came out wrong is written once more when nobody is around.
        var check = readBack()
        if check == .wrong, profile.write == .type, d.humanIdleSeconds() >= humanWindowSeconds {
            let cleared = clearMine()
            guard cleared == .empty else { return fail(.write, "写进去的字和要发的不一样", cleared) }
            if d.humanIdleSeconds() < humanWindowSeconds { return .humanBusy(Words.personNearby) }
            d.activateAndReturn()
            if let stop = typeIn() { return stop }
            check = readBack()
        }
        switch check {
        case .ok: break
        case .noButton: return clearAndFail(.send, "字写对了，但找不到发送按钮")
        case .wrong: return clearAndFail(.write, "写进去的字和要发的不一样")
        case .cut: return cutFail(.write)
        }

        // 10. Just before pressing: nobody in the app (then nothing is touched, the words stay), same
        // conversation, same words, one send button.
        let last: UINode
        switch look() {
        case .none: return clearAndFail(.write, "按发送前读不到窗口")
        case .cut: return cutFail(.write)
        case .window(let w): last = w
        }
        if humanUsingApp(d) { return .humanBusy(Words.personBeforePress, leftOurText: true) }
        let title: String
        switch checkChat(in: last) {
        case .same(let t): title = t
        case .other(let why): return clearAndFail(.chat, "按发送前对话变了。" + why)
        }
        guard let box = box(in: last), sameMessage(box.value, text) else {
            return clearAndFail(.write, "按发送前输入框里的字变了")
        }
        guard box.sends.count == 1 else { return clearAndFail(.write, "按发送前找不到发送按钮") }

        // 11. Press once, then look for an empty box and this message as the last turn of mine. Never press
        // again; when it did not show up, clear what is still ours. A read cut short counts as no read.
        let before = turns(last, profile: profile)
        _ = d.press(box.sends[0])
        var emptied: Bool?
        for _ in 0..<20 {
            d.pause(0.5)
            guard case .window(let w) = look(), let b = self.box(in: w) else { emptied = nil; continue }
            emptied = isBlank(b.value)
            let now = turns(w, profile: profile)
            if emptied == true, shows(now, before: before) { return .sent(title: title) }
        }
        let cleared = clearMine()
        switch emptied {
        case false?:
            let why = "按了一次发送，字还在输入框里，没有再按"
            return unconfirmed(cleared == .empty ? why + "。已经把这段字清掉" : why, cleared, ifEmpty: .noEffect)
        case true?:
            return unconfirmed("按了一次发送，输入框空了，但对话里看不到这句话，没有再按", cleared, ifEmpty: .unverifiable)
        case nil:
            return unconfirmed("按了一次发送，之后读不到输入框，也没看到这句话，没有再按", cleared, ifEmpty: .unverifiable)
        }
    }

    // MARK: Steps

    /// A fresh read of the window; remembers whether it was cut short.
    private func look() -> Look {
        guard let w = d.snapshot() else { lastReadCut = false; return .none }
        lastReadCut = w.cut
        return w.cut ? .cut : .window(w)
    }

    private enum ChatCheck { case same(String), other(String) }

    /// The conversation shown: the one asked for (its name), or why not.
    private func checkChat(in window: UINode) -> ChatCheck {
        guard let title = profile.conversationTitle(in: window) else { return .other("读不到现在打开的是哪个对话") }
        if profile.isNewChat(title) { return .other(Words.newChat) }
        let name = profile.chatName(title)
        if !titleMatches(title, chat: chat, rule: profile.title) {
            return .other("现在打开的是「\(name)」，不是「\(chat)」。对话名要写全；名字被截断显示的，写全名或写出显示的那段都行")
        }
        return .same(name)
    }

    private func box(in window: UINode) -> Box? {
        let inputs = findAll(profile.input, in: window)
        guard inputs.count == 1, let n = node(at: inputs[0], in: window) else { return nil }
        return Box(path: inputs[0], value: profile.boxText(n), sends: findAll(profile.send, in: window))
    }

    /// The box in a fresh, whole read; nil when there is none or the read was cut short.
    private func readBox() -> Box? {
        guard case .window(let w) = look() else { return nil }
        return box(in: w)
    }

    /// Focus the box in a fresh read and type the message piece by piece. Before each piece: nobody touched the
    /// Mac since typing began (keys this process posts do not count as a person) and the keys still land in the
    /// box. The focus read alone does not decide that: a completion menu the box opens (Antigravity's, after a
    /// "/" that starts a word) makes the app report the menu as focused while the keys still go into the box.
    /// So when the read says the box lost the focus, the box is read: holding exactly what was typed so far,
    /// the focus is set again and typing goes on; holding anything else, the keys went astray: typing stops and
    /// what it typed is cleared. The outcome when it stops.
    private func typeIn() -> SendOutcome? {
        guard let b = readBox() else {
            return lastReadCut ? .failed(.write, .unverifiable, Words.cut) : .failed(.input, .rejected, "找不到输入框")
        }
        guard d.focus(b.path) else { return clearAndFail(.write, "放不进输入框，没有打字") }
        let start = d.now()
        if typingStart == nil { typingStart = start }
        var typed = ""
        // The box's path in the latest read: a menu can add elements before it.
        var path = b.path
        for (i, piece) in typingChunks(text).enumerated() {
            if d.humanIdleSeconds() < d.now() - start {
                return .humanBusy(i == 0 ? Words.personNearby : Words.personWhileTyping, leftOurText: i > 0)
            }
            if !d.isFocused(path) {
                guard let now = landed(typed) else { return lostKeys(typed) }
                path = now
                _ = d.focus(path)
            }
            d.type(piece)
            typed += piece
        }
        return nil
    }

    /// The box holds exactly `typed` (read a few times, so keys still on their way can arrive): its path in the
    /// last read; nil when it holds something else or cannot be read.
    private func landed(_ typed: String) -> [Int]? {
        for i in 0..<keysSettleTries {
            if i > 0 { d.pause(keysSettleSeconds) }
            if let b = readBox(), loose(b.value) == loose(typed) { return b.path }
        }
        return nil
    }

    /// Typing stopped because the keys no longer reach the box: clear what was typed and say which word most
    /// likely opened a menu (the last typed word starting with "/", "@" or "#").
    private func lostKeys(_ typed: String) -> SendOutcome {
        var why = Words.keysLost
        if let word = typed.split(whereSeparator: \.isWhitespace).last(where: { $0.first.map { "/@#".contains($0) } ?? false }),
           let c = word.first {
            why += "。多半是「\(word.prefix(20))」里的「\(c)」弹出了补全菜单"
        }
        let cleared = clearMine()
        return fail(.write, cleared == .empty ? why + Words.clearedMine : why, cleared)
    }

    private func readBack() -> Readback {
        var result = Readback.wrong
        for _ in 0..<5 {
            d.pause(0.7)
            guard let b = readBox() else { result = lastReadCut ? .cut : .wrong; continue }
            guard sameMessage(b.value, text) else { result = .wrong; continue }
            if b.sends.count == 1 { return .ok }
            result = .noButton
        }
        return result
    }

    private func lastMineIsThis(_ all: [Turn]) -> Bool {
        guard let mine = all.last(where: \.mine) else { return false }
        return replyAfter(text, in: [mine]) != .messageMissing
    }

    /// The turns after the last turn of mine (all of them when there is none).
    private func afterLastMine(_ all: [Turn]) -> [Turn] {
        guard let at = all.lastIndex(where: \.mine) else { return all }
        return Array(all[(at + 1)...])
    }

    /// The window now shows this message as sent. Apps keep only the latest turns in the tree (Claude drops
    /// the oldest ones), so counting turns is not enough. When the last turn of mine already read the same
    /// before the press, a new one must show: more turns of mine, or what follows the last one changed in
    /// another way than an earlier reply going on growing.
    private func shows(_ now: [Turn], before: [Turn]) -> Bool {
        guard lastMineIsThis(now) else { return false }
        guard lastMineIsThis(before) else { return true }
        if now.filter(\.mine).count > before.filter(\.mine).count { return true }
        let was = afterLastMine(before), shown = afterLastMine(now)
        return was != shown && !onlyGrew(was, shown)
    }

    /// `new` is `old` with replies grown longer or more replies added after it, and nothing else.
    private func onlyGrew(_ old: [Turn], _ new: [Turn]) -> Bool {
        old.count <= new.count && zip(old, new).allSatisfy { $0.mine == $1.mine && $1.text.hasPrefix($0.text) }
    }

    // MARK: Clearing

    /// Clears the box only when nobody is using the app and what it holds is ours: words that are not ours are
    /// never touched. Ours: the start of (or all of) the message, or, for a typed message, anything at all when
    /// nobody has touched the Mac since typing began (the box was empty then, so the app itself changed our
    /// words, as a completion menu does). A read cut short is never acted on. Then reads what is left.
    private func clearMine() -> Cleared {
        if humanUsingApp(d) { return see(readBox()) }
        guard let (w, b) = readWindowBox() else { return .unreadable }
        let had = trimmed(b.value)
        if had.isEmpty { return see(b) }
        guard isOurs(had, in: w) else { return see(b) }
        switch profile.write {
        case .setValue:
            _ = d.setValue("", at: b.path)
            return settle(from: nil)
        case .type:
            return erase(b)
        }
    }

    /// A fresh, whole read of the window and its box; nil when either is missing or the read was cut short.
    private func readWindowBox() -> (UINode, Box)? {
        guard case .window(let w) = look(), let b = box(in: w) else { return nil }
        return (w, b)
    }

    /// Deletes a typed message with Backspace. Keys go to whatever holds the focus in the app, so the focus is
    /// set and read back first; when that fails, one Escape closes a completion menu that may hold it, and the
    /// focus is set once more; still not focused, nothing is pressed. After every round the box is read again;
    /// a round that removed nothing ends it.
    private func erase(_ start: Box) -> Cleared {
        var b = start
        var escaped = false
        for round in 0..<3 {
            let n = trimmed(b.value).unicodeScalars.count
            if n == 0 { return .empty }
            // Every later round asks again: nobody came into the app, and what is left is still ours.
            if round > 0 {
                if humanUsingApp(d) { return see(readBox()) }
                guard let (w, now) = readWindowBox() else { return .unreadable }
                guard isOurs(trimmed(now.value), in: w) else { return see(now) }
                b = now
            }
            if !d.focus(b.path) {
                guard !escaped else { return .left }
                escaped = true
                d.dismissPopup()
                guard let again = readBox() else { return .unreadable }
                b = again
                guard d.focus(b.path) else { return see(b) }
            }
            d.backspace(trimmed(b.value).unicodeScalars.count)
            let result = settle(from: n)
            guard result == .left, let now = readBox(), trimmed(now.value).unicodeScalars.count < n else { return result }
            b = now
        }
        return see(readBox())
    }

    /// Reads the box up to 5 times, 0.7 s apart, until it is empty, or (`from`: how many characters it held)
    /// until it holds fewer; what it is then.
    private func settle(from count: Int?) -> Cleared {
        var result = Cleared.unreadable
        for _ in 0..<5 {
            d.pause(0.7)
            let b = readBox()
            result = see(b)
            if result == .empty { return .empty }
            if let count, let b, result == .left, trimmed(b.value).unicodeScalars.count < count {
                // Something went; give the rest of the keys a moment, then judge again in the caller.
                return .left
            }
        }
        return result
    }

    /// The box's words with `\r\n` read as `\n` and trailing line breaks dropped.
    private func trimmed(_ s: String) -> String {
        var t = s.replacingOccurrences(of: "\r\n", with: "\n")
        while t.hasSuffix("\n") { t.removeLast() }
        return t
    }

    /// Words compared loosely: a no-break space (a rich box shows a typed trailing space as one) is a space,
    /// `\r\n` is `\n`, line breaks are dropped where the app takes only one line, trailing blanks go.
    private func loose(_ s: String) -> String {
        var t = s.replacingOccurrences(of: "\u{00A0}", with: " ").replacingOccurrences(of: "\r\n", with: "\n")
        if !profile.multiline { t = t.replacingOccurrences(of: "\n", with: "") }
        while let last = t.last, last.isWhitespace { t.removeLast() }
        return t
    }

    /// The box holds the start of (or all of) this message, compared loosely; blanks are not a start.
    private func startsMessage(_ had: String) -> Bool {
        let h = loose(had)
        return !h.isEmpty && Array(loose(text).unicodeScalars).starts(with: h.unicodeScalars)
    }

    /// Words left in the box before writing are a send's own leftover: the start of this message, at least one
    /// typing piece long (a send stops only between pieces), or the whole message when it is shorter. A person's
    /// short draft that happens to start the same way is not.
    private func isLeftover(_ had: String) -> Bool {
        let need = min(typingChunkLength, loose(text).count)
        return startsMessage(had) && loose(had).count >= need
    }

    /// Ours: the start of the message; or, for a typed message, anything when nobody has touched the Mac since
    /// typing began and the window still shows the conversation it is sent to.
    private func isOurs(_ had: String, in window: UINode) -> Bool {
        if startsMessage(had) { return true }
        guard profile.write == .type, let start = typingStart else { return false }
        guard case .same = checkChat(in: window) else { return false }
        return d.humanIdleSeconds() >= d.now() - start
    }

    private func see(_ b: Box?) -> Cleared {
        guard let b else { return .unreadable }
        return isBlank(b.value) ? .empty : .left
    }

    private func clearAndFail(_ step: SendStep, _ why: String) -> SendOutcome {
        fail(step, why, clearMine())
    }

    /// A read cut short at `step`: clear what is ours (from a whole read only), and say it could not be checked.
    private func cutFail(_ step: SendStep) -> SendOutcome {
        .failed(step, .unverifiable, Words.cut + leftover(clearMine()))
    }

    private func leftover(_ cleared: Cleared) -> String {
        switch cleared {
        case .empty: return ""
        case .left: return "。输入框里还留着字"
        case .unreadable: return "。读不到输入框里还剩什么"
        }
    }

    /// The check word follows what the box looks like after clearing; `ifEmpty` overrides the word for an
    /// empty box.
    private func fail(_ step: SendStep, _ why: String, _ cleared: Cleared, ifEmpty: CheckResult? = nil) -> SendOutcome {
        .failed(step, word(step, cleared, ifEmpty: ifEmpty), why + leftover(cleared))
    }

    private func unconfirmed(_ why: String, _ cleared: Cleared, ifEmpty: CheckResult) -> SendOutcome {
        .unconfirmed(word(.send, cleared, ifEmpty: ifEmpty), why + leftover(cleared))
    }

    private func word(_ step: SendStep, _ cleared: Cleared, ifEmpty: CheckResult?) -> CheckResult {
        switch cleared {
        case .empty: return ifEmpty ?? (step == .write ? .noEffect : .rejected)
        case .left: return .partial
        case .unreadable: return .unverifiable
        }
    }
}
