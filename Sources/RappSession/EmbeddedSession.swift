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
        run { self.input(m) }
    }

    /// On the queue: one message for A, in the order sent. A paste key there first puts this device's text on A's
    /// clipboard when it needs it (`ClipSync`); until that is done, everything sent after it waits behind it.
    private func input(_ m: Message) {
        guard !linkDown else { return }
        if pasting { return waiting.append(m) }
        if case .mouse(.down, .right, _, _, _, _) = m, clipMenuOK, clipCarrier == nil {
            return startHold(m)
        }
        if case let .key(code, mods, down) = m {
            if let held = pasteHeld, held.code == code {
                // The paste key held down repeats, then comes up: as its first press went.
                if !down { pasteHeld = nil }
                return held.sent ? deliver(m) : ()
            }
            if down {
                if isCopyChord(code, mods, clipKeys) {
                    (clipCarrier ?? self).clipSync.copyKey()
                } else if isPasteChord(code, mods, clipKeys) {
                    return startPaste(m, code: code, plain: isPlainPaste(code, mods, clipKeys))
                }
            }
        }
        deliver(m)
    }

    /// On the queue: `m` goes to A now.
    private func deliver(_ m: Message) {
        if case let .key(code, mods, true) = m, autoEnglish, remoteAscii == false,
           !(54...63).contains(code), mods & (1 << 20) == 0 {
            link.send(.selectInput(id: ""))
            remoteAscii = true
        }
        if m.isUserInput { probe.input(now: now()) }
        link.send(m)
    }

    // MARK: The clipboard (SF-261212-04)

    /// This machine's side of the clipboard. The runner activates the carrier's (the session whose screen has the
    /// machine's clipboard); another screen of the same machine uses its carrier's, so one machine has one in use.
    /// Thread-safe. Tests may replace it before the session starts.
    public internal(set) var clipSync = ClipSync()
    /// How long a `clipSet` (or an older host's `paste`) waits for its `pasted`; tests shorten it.
    var clipPutTimeout: TimeInterval = 5
    /// How long a clipboard notice stays up.
    var clipHintFor: TimeInterval = 4

    /// The session of the same machine whose link has its clipboard, when this is another of its screens (queue).
    private weak var clipCarrier: EmbeddedSession?
    /// How A's machine reads the keys, and whether its host takes `clipSet` and `clipHold` (queue).
    private var clipKeys = ClipKeys.mac
    private var clipSetOK = false
    private var clipMenuOK = false
    /// A paste key is being dealt with: what is sent meanwhile waits in `waiting` (queue).
    private var pasting = false
    private var waiting = [Message]()
    /// The paste key down now, and whether its press went to A (its repeats and its release follow it).
    private var pasteHeld: (code: UInt16, sent: Bool)?
    /// `clipSet` / `paste` sent by the clipboard, by seq; the composer's count from 1, these far from them.
    private var clipSeq: UInt32 = 0xC000_0000
    private var clipWaits = [UInt32: (String) -> Void]()

    /// The runner (any thread). `carrier`: the session of the same machine that has its clipboard; nil or this one
    /// when it is this one. `keys`: how that machine reads the keys. `clipSet`: its host takes `clipSet`. `clipMenu`:
    /// its host takes `clipHold` (capability `clip_menu`).
    public func setClipboard(carrier: EmbeddedSession?, keys: ClipKeys, clipSet: Bool, clipMenu: Bool = false) {
        run {
            self.clipCarrier = carrier === self ? nil : carrier
            self.clipKeys = keys
            self.clipSetOK = clipSet
            self.clipMenuOK = clipMenu
        }
    }

    // MARK: The right-click menu's 「粘贴」 (SF-261212-06)

    /// On the queue: a right press to a host that takes `clipHold`, in the session that has the machine's clipboard
    /// (another screen of the machine sends its right press as it is: the host holds per session, and the main screen's
    /// would never see this press). Like a paste key it holds back what follows; when this device has the later copy,
    /// `clipHold` with its text goes just before the press. Nothing is written there now, nothing is said here (a
    /// right press is not always a paste), and `ClipSync.pushed` is not called: whether the person picks 「粘贴」 is
    /// not known here, and a later paste key pushing the same text again does no harm.
    private func startHold(_ press: Message) {
        pasting = true
        prepareHold { [weak self] text in
            self?.run { self?.held(text, press: press) }
        }
    }

    /// On the queue: `clipHold` when there is a text, then the right press, then what waited, in order.
    private func held(_ text: String?, press: Message) {
        pasting = false
        if !linkDown {
            if let text { link.send(.clipHold(text)) }
            deliver(press)
        }
        let queued = waiting
        waiting = []
        queued.forEach(input)
    }

    /// On the queue: the text a menu paste would give, decided as a paste key's (`ClipSync.plan`): this device's text
    /// when it holds the later copy and it is under `inlinePasteLimit` bytes; nil otherwise (the remote's own copy, a
    /// password, not text, too long). `done` is called once, on this queue.
    private func prepareHold(done: @escaping (String?) -> Void) {
        guard !linkDown else { return done(nil) }
        let stamp = pasteboard.stamp
        var plan = clipSync.plan(stamp: stamp)
        if plan == .read {
            let local = pasteboard.pasteContent()
            plan = clipSync.withLocal(text: local.text, other: local.other, concealed: local.concealed)
        }
        if case let .push(text) = plan, text.utf8.count < inlinePasteLimit { return done(text) }
        done(nil)
    }

    /// What the paste key there turned into.
    private enum PasteOutcome {
        /// The key goes as pressed.
        case key
        /// The key does not go (nothing to paste, or the host pasted by itself); the notice, if any.
        case swallow(String?)
    }

    private func startPaste(_ key: Message, code: UInt16, plain: Bool) {
        pasting = true
        (clipCarrier ?? self).preparePaste(clipSet: clipSetOK, plain: plain) { [weak self] outcome in
            self?.run { self?.pasted(outcome, key: key, code: code) }
        }
    }

    /// On the queue: the paste is dealt with; then what waited goes, in order (a later paste waits again).
    private func pasted(_ outcome: PasteOutcome, key: Message, code: UInt16) {
        pasting = false
        switch outcome {
        case .key:
            pasteHeld = (code, true)
            if !linkDown { deliver(key) }
        case let .swallow(why):
            pasteHeld = (code, false)
            if let why { hint(why, for: clipHintFor) }
        }
        let queued = waiting
        waiting = []
        queued.forEach(input)
    }

    /// The carrier: what a paste key needs, on its queue, so it comes after any copy from A still being written here.
    /// `done` is called once, on this queue.
    private func preparePaste(clipSet: Bool, plain: Bool, done: @escaping (PasteOutcome) -> Void) {
        run { [self] in
            guard !linkDown else { return done(.key) }
            let stamp = pasteboard.stamp
            var plan = clipSync.plan(stamp: stamp)
            if plan == .read {
                // Only now is the content read: on iOS this is what shows the paste prompt.
                let local = pasteboard.pasteContent()
                plan = clipSync.withLocal(text: local.text, other: local.other, concealed: local.concealed)
            }
            switch plan {
            case .key, .read:
                done(.key)
            case let .refuse(why):
                done(.swallow(why))
            case let .push(text) where clipSet:
                put(text, writeOnly: true) { [self] error in
                    if error.isEmpty { clipSync.pushed(text, stamp: stamp) }
                    done(Self.putOutcome(error, sent: .key))
                }
            case let .push(text) where plain:
                // An older host: `paste` writes, presses its own paste key, then puts its clipboard back.
                put(text, writeOnly: false) { error in done(Self.putOutcome(error, sent: .swallow(nil))) }
            case .push:
                done(.key)  // an older host and a paste it cannot do itself: the key, as before
            }
        }
    }

    private static func putOutcome(_ error: String, sent: PasteOutcome) -> PasteOutcome {
        if error.isEmpty { return sent }
        // Another screen of the machine without its clipboard: the key alone, as before.
        if error == "no clipboard on this screen" { return .key }
        return .swallow(L10n.pasteFailed(pasteErrorMessage(error)))
    }

    /// On the queue: `text` to A's clipboard (`clipSet`, or `paste` with `writeOnly` false), inline or uploaded
    /// first; `done` gets A's error, "" when it went, on this queue.
    private func put(_ text: String, writeOnly: Bool, done: @escaping (String) -> Void) {
        clipSeq &+= 1
        let seq = clipSeq
        clipWaits[seq] = done
        let send: (PasteSource) -> Void = { [weak self] source in
            guard let self, self.clipWaits[seq] != nil else { return }
            self.link.send(writeOnly ? .clipSet(seq: seq, source) : .paste(seq: seq, source))
            self.probe.input(now: self.now())
            self.queue.asyncAfter(deadline: .now() + self.clipPutTimeout) { [weak self] in
                self?.putAnswered(seq, L10n.pasteNoAnswer)
            }
        }
        guard needsUpload(text) else { return send(.text(text)) }
        // The transfer queue and the item numbers live on main.
        DispatchQueue.main.async { [self] in
            let item = counters.nextItem()
            transfers.upload(item: item, kind: .text, uti: typeUTF8Text, name: "", data: .bytes(Array(text.utf8)),
                             label: L10n.pasteUpload) { [weak self] result in
                self?.run {
                    guard let self, !self.linkDown else { return }
                    switch result {
                    case .success: send(.item(item))
                    case let .failure(failure): self.putAnswered(seq, failure.reason)
                    }
                }
            }
        }
    }

    /// False when `seq` is not the clipboard's (or was answered already).
    @discardableResult
    private func putAnswered(_ seq: UInt32, _ error: String) -> Bool {
        guard let done = clipWaits.removeValue(forKey: seq) else { return false }
        done(error)
        return true
    }

    /// On the queue: A's clipboard changed. Written here only when it is the person's copy (`ClipSync`), the
    /// stamp taken in the same step; this queue is also where a paste is decided, so it never sees half of this.
    private func remoteCopied(id: UInt32, _ info: ClipInfo) {
        // Before `ready` nobody can have copied anything there: a host's first report is not a copy.
        guard heardReady else { return }
        var text: String?, truncated = false
        if id != 0, case let .text(s, cut) = info { (text, truncated) = (s, cut) }
        let r = clipSync.remoteCopy(text: text, truncated: truncated)
        switch r.step {
        case .ignore:
            break
        case .write:
            clipSync.settled(r.ticket, stamp: pasteboard.write(text: text ?? ""))
        case .keep:
            clipSync.settled(r.ticket, stamp: pasteboard.stamp)
        case .tooLong:
            clipSync.settled(r.ticket, stamp: pasteboard.stamp)
            hint(copyTooLongWhy, for: clipHintFor)
        }
    }

    /// On the queue: the strip says `text` for `seconds`, unless something newer replaced it meanwhile.
    private func hint(_ text: String, for seconds: TimeInterval) {
        showStatus(text)
        queue.asyncAfter(deadline: .now() + seconds) { [weak self] in
            guard let self, !self.linkDown, self.shownStatus == text else { return }
            self.showStatus(nil)
        }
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

    /// Takes clip `id` onto B's clipboard, or (insert) hands it to `onInsert`. Text is immediate;
    /// anything fetched goes through the transfer queue, which lives on the main queue.
    public func pickClip(_ id: UInt32, insert: Bool) {
        run { [self] in
            guard !linkDown else { return }  // the session already shows it is disconnected
            guard let info = history.info(id) else {
                // Only until something newer (a transfer that started meanwhile) replaces it.
                return hint(L10n.clipTooOld, for: staleClipHintFor)
            }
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
            if linkDown { failure = L10n.remoteDisconnected } else if info == nil { failure = "unknown clip" } else { failure = nil }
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
            self.dropClipWaits()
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
                self.dropClipWaits()
            }
            _ = self.surfaces.keep(only: [])
            self.onEvent?(.closed(reason: reason))
        }
    }

    /// On the queue: the link is gone; a paste waiting for A ends (screens of the machine are told so).
    private func dropClipWaits() {
        let waits = clipWaits
        clipWaits = [:]
        waits.values.forEach { $0(L10n.pasteLinkLost) }
        // Keys that waited behind a paste go nowhere now.
        pasting = false
        waiting = []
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
            onEvent?(.clips(history.entries.map { entry in
                var pickable = true
                if case .unsupported = entry.info { pickable = false }
                return ClipRow(id: entry.id, title: historyTitle(entry.info), pickable: pickable, kind: clipKind(entry.info))
            }))
            remoteCopied(id: id, info)
        case let .pasted(seq, error):
            if putAnswered(seq, error) { break }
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
