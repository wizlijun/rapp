import CoreGraphics
import Foundation
import RappCore

/// All of one embedded session's non-UI logic: the connection's messages become pictures in
/// `surfaces` and events for the runner. Everything runs on `queue` except the composer and the
/// transfer queue, which live on the main queue (values hop between the two, never shared state);
/// bad data from the remote ends this session only.
public final class EmbeddedSession {
    public let surfaces = WindowSurfaces()
    /// Called on `queue`.
    public var onEvent: ((SessionEvent) -> Void)?
    public var backingScale: CGFloat {
        didSet { if backingScale != oldValue { run { self.sendStreamIfChanged() } } }
    }

    /// Where a clip taken "into the composer" goes; the composer's `insert` unless replaced. Called on
    /// the main queue; set it on main.
    public var onInsert: ((ClipInfo, InsertPayload) -> Void)?

    /// This session's composer. **Main queue only**, like the transfer queue it sends through: the runner
    /// calls it from the channel handler; `pasted` from A hops here with its value. Its messages to A go
    /// through `send` (onto the session queue); its events come back as `.composer` on the session queue.
    public private(set) lazy var composer = EmbeddedComposer(
        pasteboard: pasteboard, transfers: transfers, counters: counters,
        send: { [weak self] in self?.send($0) },
        emit: { [weak self] in self?.post(.composer($0)) })

    private let address: RemoteAddress
    private let pasteboard: LocalPasteboard
    /// Main queue only.
    let transfers: TransferQueue
    /// Item and paste numbers for this session's connection; main queue only (the composer's).
    private let counters = SendCounters()
    private let link: MessageLink
    private let queue: DispatchQueue
    private let history: ClipHistory
    private let decoder: FrameDecoder
    private let queueKey = DispatchSpecificKey<Void>()

    private var table = [WindowInfo]()
    /// The `visible` of each window as last sent in a `.windows` event.
    private var emittedVisible = [UInt32: CGRect]()
    private var mode: Mode
    private var fps: UInt8
    private var choice: DensityChoice
    /// What B shows of one window now (`setView`); nil for all of it.
    private var view: (window: UInt32, range: CGSize, zoom: Float)?
    private var sentStream: (mode: Mode, fps: UInt8, density: Float)?
    private var pinned = false
    private var sentPinned = false
    private var focus = false
    private var sentFocus = false
    private var bytes = 0
    private var frames = 0
    /// Pings A to measure the whole path (spec 2026-11-14-rapp-network-status §3.3).
    private var probe = PathProbe()
    /// A said `ready`: pings start then (a pong must not come first, and starting the app takes time).
    private var heardReady = false
    /// Seconds for the probe; tests may replace it.
    var now: () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }
    /// The link is gone (dropped, bad data, or closed); the last pictures may still be shown.
    private var linkDown = false
    /// The pictures are released and `.closed` was reported.
    private var released = false
    /// The transfer status last reported (session queue).
    private var shownStatus: String?
    /// How long 「太旧了」 stays up; tests shorten it.
    var staleClipHintFor: TimeInterval = 5

    public init(address: RemoteAddress, choice: DensityChoice, backingScale: CGFloat, link: MessageLink,
                pasteboard: LocalPasteboard, queue: DispatchQueue, downloads: URL? = nil) {
        self.address = address
        self.choice = choice
        self.backingScale = backingScale
        self.link = link
        self.pasteboard = pasteboard
        self.transfers = TransferQueue(address: address, downloads: downloads)
        self.queue = queue
        self.mode = address.mode
        self.fps = address.fps
        self.decoder = FrameDecoder(mode: address.mode)
        self.history = ClipHistory(pasteboard: pasteboard, limit: 50, log: { _ in })
        queue.setSpecific(key: queueKey, value: ())
        link.density = viewDensity(zoom: 1, backingScale: backingScale, choice: choice, content: .zero, range: .zero)
        // The transfer queue reports on main; the runner hears it on the session queue, like every event.
        transfers.onStatus = { [weak self] status in self?.run { self?.showStatus(status) } }
        transfers.onProgress = { [weak self] in self?.post(.transferProgress($0)) }
        onInsert = { [weak self] info, payload in self?.composer.insert(info, payload) }
    }

    public func start() {
        run { [self] in
            self.link.onMessage = { [weak self] in self?.handle($0) }
            self.link.onClosed = { [weak self] in self?.disconnect(reason: $0) }
            self.link.onBytes = { [weak self] in self?.bytes += $0 }
            self.link.start()
        }
        // The transfer queue reports on main; the counter lives on the session queue.
        transfers.onBytes = { [weak self] n in self?.run { self?.bytes += n } }
    }

    /// A's last reported input source was English (session queue); nil until A reports one.
    private var remoteAscii: Bool?
    /// Switch A to English before a key (session queue); the panel pauses it while the user composes.
    private var autoEnglish = true

    /// Pauses (`false`) or resumes switching A to English before the next key.
    public func setAutoEnglish(_ on: Bool) {
        run { self.autoEnglish = on }
    }

    public func send(_ m: Message) {
        run { self.sendNow(m) }
    }

    private func sendNow(_ m: Message) {
        guard !linkDown else { return }
        guard case let .key(code, modifiers, down) = m else {
            #if os(macOS)
            if case .mouse(.down, .right, _, _, _, _) = m { offerClipboard() }
            #endif
            return deliver(m)
        }
        if pasting { return waitingKeys.append(m) }
        key(code, modifiers, down, m)
    }

    private func deliver(_ m: Message) {
        if case let .key(code, mods, true) = m, autoEnglish, remoteAscii == false,
           !(54...63).contains(code), mods & (1 << 20) == 0 {
            link.send(.selectInput(id: ""))
            remoteAscii = true
        }
        if m.isUserInput { probe.input(now: now()) }
        link.send(m)
    }

    public func setStream(mode: Mode, fps: UInt8, choice: DensityChoice, pinned: Bool = false, focus: Bool = false) {
        run {
            self.mode = mode; self.fps = fps; self.choice = choice; self.pinned = pinned; self.focus = focus
            self.sendStreamIfChanged()
        }
    }

    /// B now shows `rect` (A points) of window `window` at `zoom`: tells A, and keeps the pixel budget.
    /// Window 0 lifts the limit (then `zoom` is 1).
    public func setView(window: UInt32, rect: CanvasRect, zoom: Float) {
        run {
            guard !self.linkDown else { return }
            self.link.send(.setView(window: window, rect: rect))
            self.view = window == 0 ? nil : (window, CGSize(width: CGFloat(rect.w), height: CGFloat(rect.h)), zoom)
            self.sendStreamIfChanged()
        }
    }

    /// Presses the A menu item at `path`.
    public func menuPick(_ path: [UInt16]) {
        send(.menuPick(path))
    }

    /// 「放左上角」: moves A's window `window` to the first free top-left slot and raises it.
    public func moveToTopLeft(window: UInt32) {
        run {
            guard !self.linkDown, self.table.contains(where: { $0.id == window }) else { return }
            moveToTopLeftMessages(window: window, table: self.table).forEach { self.link.send($0) }
        }
    }

    // MARK: The clipboard (SF-261212-04)

    /// When the remote's copies come to this device and this device's text goes there.
    public let clipboardGate = ClipboardGate()

    /// The session that has this machine's clipboard, when this one is another screen of it; nil otherwise.
    public func setClipboard(active: Bool, via: EmbeddedSession? = nil, canSet: Bool = false, ctrlKeys: Bool = false) {
        clipboardGate.takesControl = ctrlKeys
        clipboardGate.setActive(active)
        run {
            self.clipboardVia = via
            self.canSetClip = canSet
        }
    }

    /// The machine takes `clipSet` (capability `clip_set`).
    private var canSetClip = false

    private weak var clipboardVia: EmbeddedSession?
    private var pasting = false
    private var ownPasteKey = false
    private var waitingKeys = [Message]()
    /// ⌘V pastes in flight, by `paste` seq. Their numbers stay clear of the composer's.
    private var pushes = [UInt32: (String) -> Void]()
    private var pushSeq: UInt32 = 0x8000_0000
    /// How long a `pasted` is waited for; tests shorten it.
    var pushTimeout: TimeInterval = 5

    /// A key on its way to A. ⌘V first puts this device's text there (R3); the keys typed meanwhile wait.
    private func key(_ code: UInt16, _ modifiers: UInt64, _ down: Bool, _ message: Message) {
        guard down else {
            // The V of a paste that went as a `paste` message never went down there.
            if code == 9, ownPasteKey { ownPasteKey = false; return }
            return deliver(message)
        }
        let gate = (clipboardVia ?? self).clipboardGate
        let ctrlToo = gate.takesControl
        guard ClipboardGate.isPasteKey(code, modifiers, ctrlToo: ctrlToo) else {
            gate.key(code, modifiers,
                     mark: ClipboardGate.isCopyKey(code, modifiers, ctrlToo: ctrlToo) ? pasteboard.changeCount : nil)
            return deliver(message)
        }
        let mark = pasteboard.changeCount
        guard gate.readsLocal(mark) else { return deliver(message) }
        let types = pasteboard.types
        let concealed = isConcealedClip(types: types)
        var text: String?
        if !concealed {
            switch pasteDecision(types: types, text: pasteboard.string) {
            case let .inlineText(s), let .textChunk(s): text = s
            default: break
            }
        }
        let step = gate.paste(text, concealed: concealed, mark: mark)
        if step != .key { ownPasteKey = true }
        switch step {
        case .key: deliver(message)
        case .secret: hint(ClipboardGate.pasteSecretText)
        case .tooLong: hint(ClipboardGate.pasteTooLongText)
        case .push:
            pasting = true
            (clipboardVia ?? self).push(text!) { [weak self] error in
                self?.run { self?.pushed(error, message) }
            }
        }
    }

    private func pushed(_ error: String, _ key: Message) {
        pasting = false
        if error == "no clipboard on this screen" {
            // Another screen on its own: the key alone, as ever.
            ownPasteKey = false
            deliver(key)
        } else if !error.isEmpty {
            hint("粘贴没成功：\(error)")
        }
        while !pasting, !waitingKeys.isEmpty { sendNow(waitingKeys.removeFirst()) }
    }

    /// One `paste` of `text` on this link: A writes it to its clipboard and presses its paste key. `done` gets "" when
    /// that went well.
    private func push(_ text: String, writeOnly: Bool = false, done: @escaping (String) -> Void) {
        run { [self] in
            guard !linkDown else { return done("远端已断开") }
            pushSeq &+= 1
            let seq = pushSeq
            pushes[seq] = done
            queue.asyncAfter(deadline: .now() + pushTimeout) { [weak self] in self?.answered(seq, "没收到远端的确认") }
            let send: (PasteSource) -> Void = { [weak self] source in
                self?.link.send(writeOnly ? .clipSet(seq: seq, source) : .paste(seq: seq, source))
            }
            if !needsUpload(text) { return send(.text(text)) }
            DispatchQueue.main.async { [self] in
                transfers.upload(item: seq, kind: .text, uti: typeUTF8Text, name: "", data: .bytes(Array(text.utf8)),
                                 label: "粘贴") { [weak self] result in
                    self?.run {
                        guard let self else { return }
                        switch result {
                        case .success: send(.item(seq))
                        case let .failure(failure): self.answered(seq, failure.reason)
                        }
                    }
                }
            }
        }
    }

    #if os(macOS)
    /// A right click there may paste from its own menu: when this device's copy is the later one, it goes to the
    /// remote's clipboard first, with no key pressed. Not on iOS: reading there shows the paste prompt at every long
    /// press after copying something.
    private func offerClipboard() {
        let via = clipboardVia ?? self
        let gate = via.clipboardGate
        guard canSetClip, gate.active else { return }
        let mark = pasteboard.changeCount
        guard gate.wantsSync(mark) else { return }
        let types = pasteboard.types
        guard !isConcealedClip(types: types) else { return }
        let text: String
        switch pasteDecision(types: types, text: pasteboard.string) {
        case let .inlineText(s), let .textChunk(s): text = s
        default: return
        }
        guard gate.paste(text, mark: mark) == .push else { return }
        via.push(text, writeOnly: true) { error in if error.isEmpty { gate.synced(mark) } }
    }
    #endif

    /// False when `seq` is not one of these pastes (or was answered already).
    @discardableResult
    private func answered(_ seq: UInt32, _ error: String) -> Bool {
        guard let done = pushes.removeValue(forKey: seq) else { return false }
        done(error)
        return true
    }

    /// The strip says `text` for a while.
    private func hint(_ text: String) {
        showStatus(text)
        queue.asyncAfter(deadline: .now() + staleClipHintFor) { [weak self] in
            // Only if nothing newer (a transfer that started meanwhile) replaced it.
            guard let self, !self.linkDown, self.shownStatus == text else { return }
            self.showStatus(nil)
        }
    }

    /// Takes clip `id` onto B's clipboard, or (insert) hands it to `onInsert`. Text is immediate;
    /// anything fetched goes through the transfer queue, which lives on the main queue.
    public func pickClip(_ id: UInt32, insert: Bool) {
        run { [self] in
            guard !linkDown else { return }  // the session already shows it is disconnected
            guard let info = history.info(id) else { return hint("取用没成功：太旧了，远端已不保留") }
            let hand: (ClipInfo, InsertPayload) -> Void = { [weak self] info, payload in
                DispatchQueue.main.async { self?.onInsert?(info, payload) }
            }
            if case .text = info {
                history.pick(id, info: info, insert: insert, transfers: transfers, pasteboard: pasteboard, onInsert: hand)
            } else {
                DispatchQueue.main.async { [self] in
                    history.pick(id, info: info, insert: insert, transfers: transfers, pasteboard: pasteboard, onInsert: hand)
                }
            }
        }
    }

    /// Takes a copy of clip `id` for the runner's `ClipCopies`. `done` always runs on the main queue.
    public func fetchCopy(_ id: UInt32, done: @escaping (Result<ClipCopy, TransferFailure>) -> Void) {
        run { [self] in
            let failure: String?
            let info = history.info(id)
            if linkDown { failure = "远端已断开" } else if info == nil { failure = "unknown clip" } else { failure = nil }
            DispatchQueue.main.async { [self] in
                if let failure { return done(.failure(TransferFailure(reason: failure))) }
                history.fetch(id, info: info!, transfers: transfers, done: done)
            }
        }
    }

    /// Main queue: stops one transfer (its `.rapp-part` stays).
    public func cancelTransfer(id: UInt32) {
        transfers.cancel(id: id)
    }

    /// Main queue (the runner's `cancel_transfer`): stops the running upload or download, drops the queued
    /// ones. A send round waiting on an upload ends with `.done(sent:failure: "")`.
    public func cancelTransfers() {
        transfers.cancel()
    }

    /// Once a second from the runner: reports the bytes received since the last call.
    public func tickTraffic() {
        run {
            guard !self.linkDown else { return }
            let n = self.bytes, f = self.frames
            self.bytes = 0
            self.frames = 0
            self.onEvent?(.traffic(bytesPerSecond: n, frames: f))
            guard self.heardReady else { return }
            let (ping, stalled) = self.probe.tick(now: self.now())
            if let ping { self.link.send(.ping(ping)) }
            if let stalled { self.onEvent?(.stalled(stalled)) }
        }
    }

    /// The link is gone but the session stays (last pictures kept); only the first call does anything.
    private func disconnect(reason: String) {
        run {
            guard !self.linkDown else { return }
            self.linkDown = true
            self.link.cancel()
            DispatchQueue.main.async { [transfers = self.transfers] in transfers.cancel() }
            self.onEvent?(.disconnected(reason: reason))
        }
    }

    /// Ends the session and releases its pictures; only the first call does anything.
    public func close(reason: String = "quit") {
        run {
            guard !self.released else { return }
            self.released = true
            if !self.linkDown {
                self.linkDown = true
                self.link.cancel()
                // The transfer queue lives on the main queue.
                DispatchQueue.main.async { [transfers = self.transfers] in transfers.cancel() }
            }
            _ = self.surfaces.keep(only: [])
            self.onEvent?(.closed(reason: reason))
        }
    }

    /// On the queue: reports `status` (nil clears it), unless the link is gone.
    private func showStatus(_ status: String?) {
        guard !linkDown else { return }
        shownStatus = status
        onEvent?(.transferStatus(status))
    }

    /// From main: delivers `e` on the session queue, unless the session has closed by then.
    private func post(_ e: SessionEvent) {
        run { [weak self] in
            guard let self, !self.linkDown else { return }
            self.onEvent?(e)
        }
    }

    /// Runs `body` on the queue (now if already there).
    private func run(_ body: @escaping () -> Void) {
        if DispatchQueue.getSpecific(key: queueKey) != nil { body() } else { queue.async(execute: body) }
    }

    private func handle(_ message: Message) {
        guard !linkDown else { return }
        let t = now()
        if let back = probe.received(now: t) { onEvent?(.stalled(back)) }
        switch message {
        case let .ready(appName, _, _):
            heardReady = true
            onEvent?(.ready(appName: appName))
            sendStreamIfChanged()
        case let .windows(newTable):
            table = newTable
            _ = surfaces.keep(only: Set(newTable.map(\.id)))
            emitWindows()
            sendStreamIfChanged()
        case let .frame(region, payload):
            let received = clock_gettime_nsec_np(CLOCK_UPTIME_RAW)
            do {
                // A held frame (full or resized, not yet at its end slice) leaves the old picture up.
                if try decoder.decode(payload) {
                    let ids = try surfaces.draw(table: table, decoder: decoder, region: region)
                    onEvent?(.surfaces(ids))
                    if table.contains(where: { info in surfaces.visible(info.id).map { $0 != emittedVisible[info.id] } ?? false }) {
                        emitWindows()
                    }
                }
                frames += 1
                let ms = (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - received) / 1_000_000
                link.send(.frameAck(processingMs: UInt16(min(ms, 65535))))
            } catch {
                disconnect(reason: "cannot decode frame: \(error)")
            }
        case let .menuBar(items):
            onEvent?(.menu(items))
        case let .clip(id, info):
            history.add(id: id, info)
            var text: String?, truncated = false
            if case let .text(s, cut) = info { text = s; truncated = cut }
            switch clipboardGate.clip(text, truncated: truncated) {
            case .write: if let text { pasteboard.follow(text: text) }
            case .tooLong: hint(ClipboardGate.clipTooLongText)
            case .none: break
            }
            // Nothing when the change was not the person's.
            clipboardGate.mark(pasteboard.changeCount)
            onEvent?(.clips(history.entries.map { entry in
                var pickable = true
                if case .unsupported = entry.info { pickable = false }
                return ClipRow(id: entry.id, title: historyTitle(entry.info), pickable: pickable, kind: clipKind(entry.info))
            }))
        case let .pasted(seq, error):
            if answered(seq, error) { break }
            // The composer lives on main: hand it the values, not this queue's state.
            DispatchQueue.main.async { [weak self] in _ = self?.composer.pasted(seq: seq, error: error) }
        case let .error(reason):
            disconnect(reason: "host says: \(reason)")
        case let .inputBlocked(by):
            onEvent?(.inputBlocked(by: by))
        case let .weak(on):
            onEvent?(.saving(level: on ? 2 : 0))
        case let .saving(level):
            onEvent?(.saving(level: Int(level)))
        case let .pong(seq):
            if let ms = probe.pong(seq: seq, now: t) { onEvent?(.rtt(ms: ms)) }
        case let .inputSource(id, name, ascii):
            remoteAscii = ascii
            onEvent?(.inputSource(id: id, name: name, ascii: ascii))
        case let .screenLocked(locked):
            onEvent?(.screenLocked(locked))
        case let .focusRegion(window, rects):
            onEvent?(.focusRegion(window: window, rects: rects))
        case let .covered(id, name, bundleID, dismissable):
            onEvent?(.covered(id: id, name: name, bundleID: bundleID, dismissable: dismissable))
        case let .appOpened(bundleID, name):
            onEvent?(.appOpened(bundleID: bundleID, name: name))
        case let .secureFocus(on):
            onEvent?(.secureFocus(on))
        case let .appState(json):
            onEvent?(.appState(json))
        case .changed:
            // A paused session's picture changed: it counts as a frame for the activity lamp.
            frames += 1
        default:
            break
        }
    }

    private func emitWindows() {
        let windows = sessionWindows()
        emittedVisible = Dictionary(windows.map { ($0.info.id, $0.visible) }, uniquingKeysWith: { $1 })
        onEvent?(.windows(windows))
    }

    private func sessionWindows() -> [SessionWindow] {
        table.map { SessionWindow(info: $0, visible: surfaces.visible($0.id) ?? CGRect(x: 0, y: 0, width: 1, height: 1)) }
    }

    /// The capture density: the plain one, or (while a part of a known window is shown) the zoomed one
    /// held to the pixel budget of the whole window.
    private func streamDensity() -> Float {
        guard let view, let info = table.first(where: { $0.id == view.window }) else {
            return viewDensity(zoom: 1, backingScale: backingScale, choice: choice, content: .zero, range: .zero)
        }
        let content = CGSize(width: CGFloat(info.rect.w), height: CGFloat(info.rect.h - Float(info.titleBar)))
        return viewDensity(zoom: CGFloat(view.zoom), backingScale: backingScale, choice: choice, content: content, range: view.range)
    }

    private func sendStreamIfChanged() {
        guard !linkDown else { return }
        let next = (mode: mode, fps: fps, density: streamDensity())
        guard streamChanged(from: sentStream, to: next) || pinned != sentPinned || focus != sentFocus else { return }
        sentStream = next
        sentPinned = pinned
        sentFocus = focus
        link.send(.setStream(mode: next.mode, fps: next.fps, density: next.density, pinned: pinned, focus: focus))
    }
}

private func clipKind(_ info: ClipInfo) -> String {
    switch info {
    case .text: return "text"
    case .image: return "image"
    case .files: return "files"
    case .data: return "data"
    case .unsupported: return "unsupported"
    }
}
