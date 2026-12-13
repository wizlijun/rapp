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
    /// Presses the key once (down and up), posted to the app's process.
    func pressKey(_ key: BoxKey)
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
public enum SendStep: String { case text, window, input, chat, write, send, clear, focus, key }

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

/// A send's outcome, with what the box held at the end and the conversation it was in.
public struct SendReport: Equatable {
    public var outcome: SendOutcome
    /// The box in the last whole read before returning; nil when that read was cut short or found no box.
    public var end: BoxEnd?
    /// The comparable part of the conversation name (`profile.chatName`) once it was recognized.
    public var title: String?
}

/// Writes `text` into the conversation named `chat` and presses send once. Every step reads the window
/// again; any check that does not hold stops it. Only words it wrote itself, exactly the words the Host left
/// there (`left`), or, for a typed message, the start of this very message left by an earlier try, are ever
/// cleared.
public func performSendReporting(_ text: String, chat: String, profile: AppProfile, driver: AppDriver,
                                 left: LeftText? = nil) -> SendReport {
    let run = SendRun(text: text, chat: chat, profile: profile, d: driver, left: left)
    let outcome = run.run()
    return SendReport(outcome: outcome, end: run.end, title: run.title)
}

public func performSend(_ text: String, chat: String, profile: AppProfile, driver: AppDriver,
                        left: LeftText? = nil) -> SendOutcome {
    performSendReporting(text, chat: chat, profile: profile, driver: driver, left: left).outcome
}

/// After trying to clear: the box is empty, still has words, or cannot be read.
private enum Cleared { case empty, left, unreadable }

/// After writing: the box holds exactly the message and there is one send button, the words are right but
/// there is not exactly one button, the words are wrong (or cannot be read), or the window read was cut short.
private enum Readback { case ok, noButton, wrong, cut }

private final class SendRun {
    let text: String
    let chat: String
    let profile: AppProfile
    let d: AppDriver
    let left: LeftText?
    private let steps: AppSteps
    /// The box in the last whole read (see `SendReport.end`).
    private(set) var end: BoxEnd?
    /// The conversation's comparable name, once recognized.
    private(set) var title: String?
    /// Writing has begun: from then on words that start the message are ours.
    private var wrote = false
    /// The Host's words found in the box at step 7, until they are cleared.
    private var hostOld: String?
    /// When typing first began (`d.now()`); nil before.
    private var typingStart: TimeInterval?

    init(text: String, chat: String, profile: AppProfile, d: AppDriver, left: LeftText?) {
        self.text = text; self.chat = chat; self.profile = profile; self.d = d; self.left = left
        steps = AppSteps(profile: profile, chat: chat, d: d)
    }

    private var lastReadCut: Bool { steps.lastReadCut }
    private func checkChat(in window: UINode) -> AppSteps.ChatCheck { steps.checkChat(in: window) }

    /// A fresh read of the window; one that is cut short or finds no window leaves no box read.
    private func look() -> AppSteps.Look {
        let l = steps.look()
        if case .window = l {} else { end = nil }
        return l
    }

    /// The box in `window`; every read of it is what the report's `end` follows.
    private func box(in window: UINode) -> AppSteps.Box? {
        let b = steps.box(in: window)
        end = b.map { endOf($0.value) }
        return b
    }

    private func readBox() -> AppSteps.Box? {
        guard case .window(let w) = look() else { return nil }
        return box(in: w)
    }

    /// Whose words `value` holds: none; the Host's old words not cleared yet (all or the start of them); the start
    /// of (or all of) the message once this send has written; anything else is someone's.
    private func endOf(_ value: String) -> BoxEnd {
        if isBlank(value) { return .empty }
        let words = boxWords(value)
        if words.isEmpty { return .empty }
        if let hostOld, Array(hostOld.unicodeScalars).starts(with: words.unicodeScalars) { return .mine(value) }
        if wrote, Array(boxWords(text).unicodeScalars).starts(with: words.unicodeScalars) { return .mine(value) }
        return .other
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
        switch steps.restoreIfMinimized() {
        case .notMinimized: break
        case .person: return .humanBusy(Words.personNearby)
        case .cut: return .failed(.input, .unverifiable, Words.cut)
        case .restored(let w):
            restored = true
            if let w { window = w }
        }

        // 4. Exactly one input box.
        let inputs = findAll(profile.input, in: window)
        guard inputs.count == 1 else {
            return .failed(.input, .rejected, inputs.isEmpty ? "找不到输入框" : "输入框不止一个，不知道该写哪个")
        }

        // 5. The right conversation.
        switch checkChat(in: window) {
        case .same(let t): title = t
        case .other(let why): return .failed(.chat, .rejected, why)
        }

        // 6. The app is not busy.
        if profile.isBusy(window) { return .appBusy }

        // 7. The box is empty, or holds words this send clears first when nobody is using the app: exactly the
        // words the Host left in this conversation (`left`); or, for a typed message, the start of this very
        // message (a send before stopped half way and could not clear), which is then typed again. Any other
        // words are someone's, not sent yet.
        guard let first = box(in: window) else { return .humanBusy(Words.unsentWords) }
        var activated = false
        if !isBlank(first.value) {
            let hostLeft = title.map { isHostText(first.value, title: $0, left: left) } ?? false
            guard hostLeft || (profile.write == .type && isLeftover(first.value)) else {
                return .humanBusy(Words.unsentWords)
            }
            hostOld = boxWords(first.value)
            end = endOf(first.value)
            if hostLeft, humanUsingApp(d) { return .humanBusy(Words.personInApp) }
            if restored && profile.activateAfterRestore {
                if d.humanIdleSeconds() < humanWindowSeconds { return .humanBusy(Words.personNearby) }
                d.activateAndReturn()
                activated = true
            }
            if hostLeft {
                let cleared = clearHostText(first, steps: steps)
                end = cleared.end
                guard cleared.cleared else {
                    switch cleared.stop {
                    case .person?: return .humanBusy(Words.personInApp)
                    case .otherChat?:
                        end = nil
                        return .failed(.chat, .rejected, "清框里你留下的字时对话变了，没往下打字")
                    case .noFocus?, nil: break
                    }
                    return cleared.end == nil
                        ? .failed(.clear, .unverifiable, "清了框里你留下的字，之后读不到输入框，没往下打字")
                        : .failed(.clear, .partial, "框里你留下的字没清干净，没往下打字")
                }
            } else {
                let cleared = clearMine()
                if cleared != .empty {
                    if humanUsingApp(d) { return .humanBusy(Words.personInApp, leftOurText: true) }
                    return fail(.write, Words.leftoverStuck, cleared)
                }
            }
            hostOld = nil
        }

        // 8. Write.
        wrote = true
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
        if humanUsingApp(d) {
            _ = box(in: last)
            return .humanBusy(Words.personBeforePress, leftOurText: true)
        }
        let title: String
        switch checkChat(in: last) {
        case .same(let t): title = t; self.title = t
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
            if emptied == true, steps.shows(text, now: now, before: before) { return .sent(title: title) }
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
                if i > 0 { _ = readBox() }   // only reads: the report says what was typed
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

    // MARK: Clearing

    /// Clears the box only when nobody is using the app and what it holds is ours: words that are not ours are
    /// never touched. Ours: the start of (or all of) the message, or, for a typed message, anything at all when
    /// nobody has touched the Mac since typing began (the box was empty then, so the app itself changed our
    /// words, as a completion menu does). A read cut short is never acted on. Then reads what is left.
    private func clearMine() -> Cleared {
        if humanUsingApp(d) { return see(readBox()) }
        guard case .window(let w) = look(), let b = box(in: w) else { return .unreadable }
        let had = boxWords(b.value)
        if had.isEmpty { return see(b) }
        guard isOurs(had, in: w) else { return see(b) }
        let cleared = clearHostText(b, steps: steps) { value, window in self.isOurs(boxWords(value), in: window) }
        if cleared.cleared { end = .empty; return .empty }
        guard let value = cleared.value else { end = nil; return .unreadable }
        end = endOf(value)
        return .left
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

    private func see(_ b: AppSteps.Box?) -> Cleared {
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
