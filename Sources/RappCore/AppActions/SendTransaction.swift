import Foundation

/// 对一个图形 app 动手的全部办法。路径指最近一次 `window()` 里的节点。
public protocol AppDriver: AnyObject {
    /// 主窗口；有几个就挑面积最大的；没有返回 nil。
    func window() -> UINode?
    var isMinimized: Bool { get }
    func restore()
    func minimize()
    /// 激活目标 app，马上切回原来的前台。
    func activateAndReturn()
    /// 最近 60 秒有人在这个 app 里打过字或点过；不算自己投的事件。
    func humanUsingApp() -> Bool
    /// 整台设备多久没人操作；不算自己投的事件。
    func humanIdleSeconds() -> Double
    func setValue(_ text: String, at path: [Int])
    /// 先把焦点放进去；换行按 Shift+回车。
    func type(_ text: String, at path: [Int])
    func press(at path: [Int])
    func clear(at path: [Int])
    func pause(_ seconds: Double)
}

public enum CheckResult: String {
    case verified = "已核实", unverifiable = "无法核实", noEffect = "疑似没生效", partial = "部分生效", rejected = "被拒绝"
}

public enum SendStep: String { case text, window, input, chat, empty, write, send }

public enum SendOutcome: Equatable {
    case sent(title: String, wasMinimized: Bool)
    case humanBusy
    /// app 自己还在忙（出字、等确认），什么都没写。
    case appBusy
    /// `detail` 是给人看的中文。
    case failed(SendStep, CheckResult, detail: String)
}

/// 把一段话发到当前对话。任何一步核对不过就停，发送按钮最多按一次。
public func performSend(_ text: String, chat: String, profile: AppProfile, driver: AppDriver) -> SendOutcome {
    SendTransaction(text: text, chat: chat, profile: profile, driver: driver).run()
}

/// 有人在用按这么多秒算。
private let humanWindow: Double = 60

private struct SendTransaction {
    let text: String
    let chat: String
    let profile: AppProfile
    let driver: AppDriver

    /// 一次读到的窗口和里面唯一的输入框。动过手以后要重新读。
    private struct Screen {
        var window: UINode
        var input: [Int]
        var value: String
        var empty: Bool { value.allSatisfy(\.isWhitespace) }
    }

    func run() -> SendOutcome {
        if let reason = profile.refusal(for: text) { return .failed(.text, .rejected, detail: reason) }
        guard driver.window() != nil else { return .failed(.window, .rejected, detail: "找不到这个应用的窗口") }
        if driver.humanUsingApp() { return .humanBusy }

        let wasMinimized = driver.isMinimized
        if wasMinimized {
            if driver.humanIdleSeconds() < humanWindow { return .humanBusy }
            driver.restore()
            if profile.activateAfterRestore { driver.activateAndReturn() }
        }

        guard let start = waitForInput() else {
            return .failed(.input, .rejected, detail: "没找到唯一的输入框，一个字都没写")
        }
        if let title = profile.conversationTitle(in: start.window),
           profile.newChatTitles.contains(where: { $0.caseInsensitiveCompare(title) == .orderedSame }) {
            return .failed(.chat, .rejected, detail: "这是还没开始的新对话，发出第一句后名字会变。先在里面发一句，再用改后的名字")
        }
        if let problem = chatProblem(start.window) { return .failed(.chat, .rejected, detail: problem) }
        if profile.isBusy(start.window) { return .appBusy }
        if !start.empty { return .humanBusy }

        write(start)
        var written = readBack()
        // 字对了只是没有发送按钮时不重打：重打也变不出按钮。
        if written == .mismatch, profile.write == .type, !driver.humanUsingApp(), driver.humanIdleSeconds() >= humanWindow {
            // 还原过的窗口不激活一次，逐字投不进。框确实空了才重打。
            if let left = clearOwnText() { return writeFailed(left) }
            driver.activateAndReturn()
            guard let again = read() else { return writeFailed(.unknown) }
            if let problem = chatProblem(again.window) { return .failed(.chat, .rejected, detail: problem) }
            // 刚才打的字可能排着队，激活这一下才落进来，按自己的字清。
            if !again.empty { return writeFailed(clearOwnText() ?? .gone) }
            write(again)
            written = readBack()
        }
        switch written {
        case .matched: break
        case .noSendButton: return abandon(.send, "字写进去了，但找不到发送按钮")
        case .mismatch: return writeFailed(clearOwnText() ?? .gone)
        }
        return pressSend(wasMinimized: wasMinimized)
    }

    private func pressSend(wasMinimized: Bool) -> SendOutcome {
        if driver.humanUsingApp() {
            return .failed(.send, .partial, detail: "有人在操作这个应用，停下了，没按发送，输入框里的字没动")
        }
        guard let screen = read() else { return abandon(.send, "按发送前找不到输入框了") }
        if let problem = chatProblem(screen.window) { return abandon(.chat, problem) }
        guard let title = profile.conversationTitle(in: screen.window),
              sameMessage(screen.value, text), let button = sendButton(screen.window) else {
            return abandon(.send, "按发送前输入框或发送按钮变了")
        }
        let before = mine(screen.window)
        driver.press(at: button)

        var emptied = false
        for _ in 0..<20 {
            driver.pause(0.5)
            // 读不到输入框就说不准发没发出去，按「无法核实」报。
            guard let after = read() else { emptied = true; continue }
            emptied = after.empty
            // 只看我说过的话变没变：上一条还在出字，或者和上一条说得一样，都不算发出去了。
            let said = mine(after.window)
            if emptied, said != before, let last = said.last,
               replyAfter(text, in: [last]) != .messageMissing {
                return .sent(title: title, wasMinimized: wasMinimized)
            }
        }
        return emptied
            ? .failed(.send, .unverifiable, detail: "按了发送，但对话里没看到这句话。没有再发")
            : .failed(.send, .noEffect, detail: "按了发送，字还在输入框里。没有再发")
    }

    // MARK: - 读

    private func read() -> Screen? {
        guard let window = driver.window() else { return nil }
        let inputs = findAll(profile.input, in: window)
        guard inputs.count == 1, let box = node(at: inputs[0], in: window) else { return nil }
        return Screen(window: window, input: inputs[0], value: box.value)
    }

    /// 最多读 5 次，每次隔 1 秒。
    private func waitForInput() -> Screen? {
        for attempt in 0..<5 {
            if attempt > 0 { driver.pause(1) }
            if let screen = read() { return screen }
        }
        return nil
    }

    private func sendButton(_ window: UINode) -> [Int]? {
        let buttons = findAll(profile.send, in: window)
        return buttons.count == 1 ? buttons[0] : nil
    }

    private func mine(_ window: UINode) -> [Turn] {
        turns(window, profile: profile).filter(\.mine)
    }

    /// 当前对话不是要发的那条时，说明原因。
    private func chatProblem(_ window: UINode) -> String? {
        guard let title = profile.conversationTitle(in: window) else { return "读不到当前对话的名字" }
        if titleMatches(title, chat: chat) { return nil }
        return "当前对话是「\(title)」，不是「\(chat)」"
    }

    // MARK: - 写和清

    private func write(_ screen: Screen) {
        switch profile.write {
        case .setValue: driver.setValue(text, at: screen.input)
        case .type: driver.type(text, at: screen.input)
        }
    }

    private enum Readback { case matched, noSendButton, mismatch }

    /// 等到读回和要发的一样，并且发送按钮出来了。最多读 5 次，按最后一次读到的说。
    private func readBack() -> Readback {
        var last = Readback.mismatch
        for _ in 0..<5 {
            driver.pause(0.7)
            guard let screen = read(), sameMessage(screen.value, text) else {
                last = .mismatch
                continue
            }
            if sendButton(screen.window) != nil { return .matched }
            last = .noSendButton
        }
        return last
    }

    /// 清完以后框里剩下什么。
    private enum Leftover {
        case gone, text, human, otherChat, unknown

        var sentence: String {
            switch self {
            case .gone: return "输入框已经清空"
            case .text: return "输入框里还有字，没清掉"
            case .human: return "有人在操作这个应用，输入框里的字没动"
            case .otherChat: return "对话换了，输入框里的字没动"
            case .unknown: return "找不到输入框，不知道里面还有没有字"
            }
        }
    }

    /// 清掉自己写的字。框空了返回 nil，否则说明为什么还不能算空。
    private func clearOwnText() -> Leftover? {
        guard let screen = read() else { return .unknown }
        if screen.empty { return nil }
        // 有人上手了，或者换到了别的对话而框里不是我这段：那可能是人的草稿，不能清。
        if driver.humanUsingApp() { return .human }
        if !sameMessage(screen.value, text), chatProblem(screen.window) != nil { return .otherChat }
        driver.clear(at: screen.input)
        for _ in 0..<5 {
            driver.pause(0.7)
            if read()?.empty == true { return nil }
        }
        return read() == nil ? .unknown : .text
    }

    /// 框里可能还有字时不能说「被拒绝」；清干净了用 `whenGone`。
    private func checkResult(_ left: Leftover, whenGone: CheckResult) -> CheckResult {
        switch left {
        case .gone: return whenGone
        case .unknown: return .unverifiable
        case .text, .human, .otherChat: return .partial
        }
    }

    /// 写进去以后决定不按发送：清掉自己的字，照实说框里还剩什么。
    private func abandon(_ step: SendStep, _ why: String) -> SendOutcome {
        let left = clearOwnText() ?? .gone
        return .failed(step, checkResult(left, whenGone: .rejected), detail: "\(why)，没按发送。\(left.sentence)")
    }

    private func writeFailed(_ left: Leftover) -> SendOutcome {
        return .failed(.write, checkResult(left, whenGone: .noEffect), detail: "写进去以后核对不过（读回的字不一样，或发送按钮没出来），没按发送。\(left.sentence)")
    }
}
