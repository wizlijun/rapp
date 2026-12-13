import Foundation

// rapp app clear / key / peek: act only on the words the Host left in the input box (or press Esc), read the box
// back after every step and stop at the first check that does not hold. Nothing is stored here: the service
// hands over what it wrote down (`left`), and the card's words for Return (`expect`).

public enum BoxOutcome: Equatable {
    /// The words cleared ("" when the box was empty already).
    case cleared(String)
    /// Every key was pressed; `changed`: an Esc changed the words in the box.
    case keys(changed: Bool)
    /// Return sent the words and they showed in the conversation.
    case sent
    /// The Host's words in the box.
    case peeked(String)
    case humanBusy(String)
    case appBusy
    /// The box holds no words of the Host (or nothing to send); nothing was done to it.
    case notMine(String)
    /// The words in the box are not the card's words; Return was not pressed.
    case changed(String)
    case failed(SendStep, CheckResult, String)
    /// Return was pressed once and the words did not show as sent: what happened is unknown. Never pressed again.
    case unconfirmed(CheckResult, String)
}

public struct BoxReport: Equatable {
    public var outcome: BoxOutcome
    /// The box in the last whole read; nil when there was none.
    public var end: BoxEnd?
    /// The comparable part of the conversation name, once recognized.
    public var title: String?
    /// The box in the first whole read.
    public var before: String?
    /// Keys actually pressed.
    public var pressed: Int
    /// The raw box behind `end` (also someone's words, which `end` does not carry); nil when `end` is nil or,
    /// after a clear, `.other`.
    public var box: String?

    public init(outcome: BoxOutcome, end: BoxEnd? = nil, title: String? = nil, before: String? = nil, pressed: Int = 0,
                box: String? = nil) {
        self.outcome = outcome; self.end = end; self.title = title; self.before = before; self.pressed = pressed
        self.box = box
    }
}

/// The most keys one `rapp app key` presses.
public let maxKeys = 20

public struct KeyWordsError: Error, Equatable {
    public var reason: String
    public init(reason: String) { self.reason = reason }
}

/// The keys as the Host wrote them: only delete, enter and esc, at most `maxKeys`, one enter and only at the end.
public func parseKeys(_ words: [String]) -> Result<[BoxKey], KeyWordsError> {
    if words.isEmpty { return .failure(KeyWordsError(reason: "要写要按的键")) }
    var keys: [BoxKey] = []
    for w in words {
        guard let k = BoxKey(rawValue: w) else { return .failure(KeyWordsError(reason: "只能按 delete、enter、esc")) }
        keys.append(k)
    }
    if keys.count > maxKeys { return .failure(KeyWordsError(reason: "一次最多按 \(maxKeys) 个键")) }
    if let at = keys.firstIndex(of: .enter), at != keys.count - 1 {
        return .failure(KeyWordsError(reason: "enter 只能放在最后，只能有一个"))
    }
    return .success(keys)
}

/// Clears the words in the box when they are exactly the words the Host left (`left`) in this conversation.
public func performClear(chat: String, left: LeftText?, profile: AppProfile, driver: AppDriver) -> BoxReport {
    BoxRun(chat: chat, left: left, profile: profile, d: driver).clear()
}

/// Presses `keys` one by one (see `parseKeys`). Delete and Return act only on the Host's words; Return also needs
/// the box to read exactly `expect`. Esc, like delete, only on an empty box or the Host's words. In a `setValue`
/// app delete sets the box to its words less the last Character (Grok Bot ignores a posted Delete); a `type` app
/// gets the Delete key. Return presses the app's send button the way `send` does, in every app.
public func performKeys(_ keys: [BoxKey], chat: String, left: LeftText?, expect: String?,
                        profile: AppProfile, driver: AppDriver) -> BoxReport {
    BoxRun(chat: chat, left: left, profile: profile, d: driver).keys(keys, expect: expect)
}

/// Reads the box once; presses nothing.
public func performPeek(chat: String, left: LeftText?, profile: AppProfile, driver: AppDriver) -> BoxReport {
    BoxRun(chat: chat, left: left, profile: profile, d: driver).peek()
}

private enum BoxWords {
    static let notMineUntouched = "框里不是你留下的字，没动"
    static let notMineNoEnter = "框里不是你留下的字，没按回车"
    static let emptyNoEnter = "输入框是空的，没有可发的字"
    static let changedNoEnter = "框里的字变了，没按回车"
    static let personMidClear = "清到一半有人用起了这个应用，停下了"
}

private final class BoxRun {
    let profile: AppProfile
    let d: AppDriver
    let left: LeftText?
    private let steps: AppSteps
    private var end: BoxEnd?
    /// The raw box behind `end`.
    private var last: String?
    private var title: String?
    private var before: String?
    private var pressed = 0
    /// The window was restored from minimized by this run.
    private var restored = false
    private var activated = false
    /// The Host's words in the box as they are now (`boxWords`); nil: the box holds none.
    private var host: String?

    init(chat: String, left: LeftText?, profile: AppProfile, d: AppDriver) {
        self.profile = profile; self.d = d; self.left = left
        steps = AppSteps(profile: profile, chat: chat, d: d)
    }

    private func report(_ outcome: BoxOutcome) -> BoxReport {
        BoxReport(outcome: outcome, end: end, title: title, before: before, pressed: pressed, box: last)
    }

    /// A whole read of the box (nil: none): `end` and `last` follow it.
    private func saw(_ value: String?) {
        last = value
        end = value.map(endOf)
    }

    /// Whose words `value` holds: none, the Host's (exactly as they are now), or someone's.
    private func endOf(_ value: String) -> BoxEnd {
        let words = boxWords(value)
        if isBlank(value) || words.isEmpty { return .empty }
        if let host, words == host { return .mine(value) }
        return .other
    }

    /// A fresh whole read of the window, the conversation checked again, and its box; `end` follows it.
    private enum Read { case box(AppSteps.Box, UINode), stop(BoxOutcome) }
    private func read(_ what: String) -> Read {
        switch steps.look() {
        case .none: saw(nil); return .stop(.failed(.window, .rejected, what + "找不到这个应用的窗口"))
        case .cut: saw(nil); return .stop(.failed(.window, .unverifiable, what + Words.cut))
        case .window(let w):
            if case .other(let why) = steps.checkChat(in: w) {
                saw(nil)
                return .stop(.failed(.chat, .rejected, what + "对话变了。" + why))
            }
            guard let b = steps.box(in: w) else { saw(nil); return .stop(.failed(.input, .rejected, what + "找不到输入框")) }
            saw(b.value)
            return .box(b, w)
        }
    }

    /// The steps every action takes first, in the order `send` takes them: a whole window, nobody in the app, a
    /// minimized window restored when nobody is around, one input box, the right conversation, the app not busy.
    /// The box in that read, or why it stopped.
    private func start() -> Result<AppSteps.Box, Stop> {
        var window: UINode
        switch steps.look() {
        case .none: return .failure(Stop(.failed(.window, .rejected, "找不到这个应用的窗口")))
        case .cut: return .failure(Stop(.failed(.window, .unverifiable, Words.cut)))
        case .window(let w): window = w
        }
        if humanUsingApp(d) { return .failure(Stop(.humanBusy(Words.personInApp))) }
        switch steps.restoreIfMinimized() {
        case .notMinimized: break
        case .person: return .failure(Stop(.humanBusy(Words.personNearby)))
        case .cut: return .failure(Stop(.failed(.input, .unverifiable, Words.cut)))
        case .restored(let w):
            restored = true
            if let w { window = w }
        }
        let inputs = findAll(profile.input, in: window)
        guard inputs.count == 1 else {
            return .failure(Stop(.failed(.input, .rejected, inputs.isEmpty ? "找不到输入框" : "输入框不止一个，不知道该动哪个")))
        }
        switch steps.checkChat(in: window) {
        case .same(let t): title = t
        case .other(let why): return .failure(Stop(.failed(.chat, .rejected, why)))
        }
        if profile.isBusy(window) { return .failure(Stop(.appBusy)) }
        guard let b = steps.box(in: window) else { return .failure(Stop(.failed(.input, .rejected, "找不到输入框"))) }
        before = b.value
        if let title, isHostText(b.value, title: title, left: left) { host = boxWords(b.value) }
        saw(b.value)
        return .success(b)
    }

    private struct Stop: Error { let outcome: BoxOutcome; init(_ o: BoxOutcome) { outcome = o } }

    /// After a restore, activate the app once and bring the front app back, when nobody has used the device for
    /// a minute. nil: done (or not needed); otherwise why it stopped.
    private func activateOnce() -> BoxOutcome? {
        guard restored, !activated else { return nil }
        if d.humanIdleSeconds() < humanWindowSeconds { return .humanBusy(Words.personNearby) }
        d.activateAndReturn()
        activated = true
        return nil
    }

    // MARK: clear

    func clear() -> BoxReport {
        let first: AppSteps.Box
        switch start() {
        case .failure(let s): return report(s.outcome)
        case .success(let b): first = b
        }
        guard let had = host else {
            return report(end == .empty ? .cleared("") : .notMine(BoxWords.notMineUntouched))
        }
        if humanUsingApp(d) { return report(.humanBusy(Words.personInApp)) }
        if profile.activateAfterRestore, let stop = activateOnce() { return report(stop) }
        let cleared = clearHostText(first, steps: steps)
        end = cleared.end
        switch cleared.end {
        case .mine(let s)?: last = s
        case .empty?: last = ""
        default: last = nil
        }
        if cleared.cleared { host = nil; return report(.cleared(had)) }
        switch cleared.stop {
        case .noFocus?: return report(.failed(.focus, .rejected, "焦点放不进输入框，没动框里的字"))
        case .person?: return report(.humanBusy(BoxWords.personMidClear))
        case .otherChat?:
            saw(nil)
            return report(.failed(.chat, .rejected, "清到一半对话变了，停下了"))
        case nil: break
        }
        switch cleared.end {
        case nil: return report(.failed(.clear, .unverifiable, "清了框里你留下的字，之后读不到输入框"))
        case .mine?: return report(.failed(.clear, .partial, "清了，但框里还有你留下的字"))
        case _?: return report(.failed(.clear, .partial, "清了，但框里还有字，不是你留下的那段"))
        }
    }

    // MARK: peek

    func peek() -> BoxReport {
        switch start() {
        case .failure(let s): return report(s.outcome)
        case .success: break
        }
        if let host { return report(.peeked(host)) }
        return report(.notMine(end == .empty ? BoxWords.emptyNoEnter : BoxWords.notMineNoEnter))
    }

    // MARK: key

    func keys(_ keys: [BoxKey], expect: String?) -> BoxReport {
        let startedAt = d.now()
        switch start() {
        case .failure(let s): return report(s.outcome)
        case .success: break
        }
        var changed = false
        for (n, key) in keys.enumerated() {
            let i = n + 1
            // 1. Nobody in the app, nobody touched the device since this run began (posted keys do not count).
            if humanUsingApp(d) || d.humanIdleSeconds() < d.now() - startedAt {
                return report(.humanBusy("按第 \(i) 个键之前有人动了这台电脑，停下了。前面按了 \(pressed) 个"))
            }
            // 2. The box again, and whose words it holds.
            let box: AppSteps.Box, window: UINode
            switch read("按第 \(i) 个键之前") {
            case .stop(let o): return report(o)
            case .box(let b, let w): box = b; window = w
            }
            let words = boxWords(box.value)
            let mine = end.map { if case .mine = $0 { return true } else { return false } } ?? false
            switch key {
            case .delete:
                if end == .empty { continue }
                if !mine { return report(.notMine(BoxWords.notMineUntouched)) }
            case .enter:
                if words != boxWords(expect ?? "") { return report(.changed(BoxWords.changedNoEnter)) }
                if end == .empty { return report(.notMine(BoxWords.emptyNoEnter)) }
                if !mine { return report(.notMine(BoxWords.notMineNoEnter)) }
                guard box.sends.count == 1 else {
                    return report(.failed(.key, .rejected, "找不到发送按钮，没按回车。前面按了 \(pressed) 个"))
                }
            case .esc:
                // Some apps take the words away on Esc: only on an empty box or the Host's words.
                if end != .empty && !mine { return report(.notMine(BoxWords.notMineUntouched)) }
            }
            if let stop = activateOnce() { return report(stop) }
            // Return: the send button, pressed once like `send` presses it (no focus needed, no key posted).
            if key == .enter {
                let before = turns(window, profile: profile)
                _ = d.press(box.sends[0])
                pressed += 1
                return report(afterEnter(words, before: before))
            }
            // 3. The focus in the box, read back.
            if !d.focus(box.path) {
                return report(.failed(.focus, .rejected, "按第 \(i) 个键之前焦点放不进输入框，停下了。前面按了 \(pressed) 个"))
            }
            // 4. Press once and read what it did. Delete in a `setValue` app: the words less the last Character,
            // read until the box shows them (up to 5 reads).
            var now: AppSteps.Box?
            if key == .delete, profile.write == .setValue {
                var prefix = words
                prefix.removeLast()
                _ = d.setValue(prefix, at: box.path)
                pressed += 1
                for _ in 0..<5 {
                    d.pause(0.3)
                    now = steps.readBox()
                    if let n = now, boxWords(n.value) == boxWords(prefix) { break }
                }
            } else {
                d.pressKey(key)
                pressed += 1
                d.pause(0.3)
                now = steps.readBox()
            }
            guard let now else {
                saw(nil)
                return report(.failed(.key, .unverifiable, "按了第 \(i) 个键，之后读不到输入框，停下了"))
            }
            let left = boxWords(now.value)
            switch key {
            case .delete:
                if left == words {
                    saw(now.value)
                    return report(.failed(.key, .noEffect, "按了第 \(i) 个键，框里的字没变，停下了"))
                }
                let was = Array(words.unicodeScalars), rest = Array(left.unicodeScalars)
                let fits = profile.write == .setValue
                    ? left == boxWords(String(words.dropLast()))
                    : rest.count < was.count && was.starts(with: rest)
                guard fits else {
                    host = nil
                    saw(now.value)
                    return report(.failed(.key, .partial, "按了第 \(i) 个键，框里的字对不上了，停下了"))
                }
                host = left.isEmpty ? nil : left
            case .esc:
                if left != words { changed = true; host = nil }
            case .enter:
                break
            }
            saw(now.value)
        }
        return report(.keys(changed: changed))
    }

    /// After Return: read every 0.5 s, at most 20 times, for an empty box and the words shown as the last turn of
    /// mine. Never pressed again. A read cut short counts as no read.
    private func afterEnter(_ text: String, before: [Turn]) -> BoxOutcome {
        var emptied: Bool?
        for _ in 0..<20 {
            d.pause(0.5)
            guard case .window(let w) = steps.look(), let b = steps.box(in: w) else { emptied = nil; saw(nil); continue }
            saw(b.value)
            emptied = isBlank(b.value)
            if emptied == true, steps.shows(text, now: turns(w, profile: profile), before: before) {
                host = nil
                return .sent
            }
        }
        switch emptied {
        case false?: return .unconfirmed(.noEffect, "按了一次回车，字还在输入框里，没有再按")
        case true?: return .unconfirmed(.unverifiable, "按了一次回车，输入框空了，但对话里看不到这句话，没有再按")
        case nil: return .unconfirmed(.unverifiable, "按了一次回车，之后读不到输入框，也没看到这句话，没有再按")
        }
    }
}
