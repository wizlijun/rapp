import AppKit
import CoreGraphics
import CoreVideo
import Foundation
import Network
import RappCore

private func describe(_ error: Error) -> String {
    if let e = error as? HostError { return e.description }
    if let e = error as? CodecError { return e.description }
    return error.localizedDescription
}

/// Runs one session at a time; a second valid hello takes it over.
final class Server {
    private let options: HostServeOptions
    private let output: WorkerOutput
    private let queue = DispatchQueue(label: "rapp.server")
    private var listener: NWListener?
    private var session: Session?
    private let sideSlots = SideSlots()
    private var sides: [ObjectIdentifier: SideConnection] = [:]
    private var intakes: Set<Intake> = []
    /// Device names from rapp-service, by the peer port of its connection to this worker (R2).
    private var peerNames = PeerNames()
    /// Peer ports rapp-service marked as probes (stdin `probe`), newest last; each is used once.
    private var probePorts: [UInt16] = []

    init(options: HostServeOptions, output: WorkerOutput) {
        self.options = options
        self.output = output
    }

    func start() throws {
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let parameters = NWParameters(tls: nil, tcp: tcp)
        parameters.allowLocalEndpointReuse = true
        // Port 0 lets the system pick one; the `listening` line reports it.
        let nwPort = NWEndpoint.Port(rawValue: options.port) ?? .any
        let listener: NWListener
        if let bind = options.bind {
            parameters.requiredLocalEndpoint = .hostPort(host: NWEndpoint.Host(bind), port: nwPort)
            listener = try NWListener(using: parameters)
        } else {
            listener = try NWListener(using: parameters, on: nwPort)
        }
        let (output, requested) = (self.output, options.port)
        listener.stateUpdateHandler = { [weak listener] state in
            switch state {
            case .ready:
                let port = listener?.port?.rawValue ?? requested
                output.log("listening on \(port)")
                output.emit(.listening(port: port))
            case let .failed(error):
                output.finish(ExitCode.runtime, "cannot listen on port \(requested): \(error.localizedDescription)")
            default:
                break
            }
        }
        listener.newConnectionHandler = { [weak self] connection in self?.accept(connection) }
        listener.start(queue: queue)
        self.listener = listener
    }

    /// Ends the current session, if any; the host keeps listening.
    func kick() {
        queue.async { self.session?.fail("kicked by the host") }
    }

    /// Ends the current session, if any, then exits 0.
    func stop(_ reason: String) {
        queue.async {
            self.session?.end("host stopped")
            self.output.finish(ExitCode.ok, reason)
        }
    }

    /// rapp-service names the device behind its connection from local port `port` (stdin `peer`).
    func peer(port: UInt16, name: String) {
        queue.async { self.peerNames.set(name, for: port) }
    }

    /// rapp-service's connection from local port `port` only reads the app's state (stdin `probe`): it opens the
    /// app quietly, and it is refused while a session runs instead of taking it over.
    func probe(port: UInt16) {
        queue.async {
            self.probePorts.removeAll { $0 == port }
            self.probePorts.append(port)
            if self.probePorts.count > peerNamesKept { self.probePorts.removeFirst(self.probePorts.count - peerNamesKept) }
            self.output.emit(.probing(port: port))
        }
    }

    /// Another device just operated A (stdin `yield`): this session's input waits (R7, R8).
    func yieldTo(_ by: String) {
        queue.async { self.session?.yielded(to: by) }
    }

    /// Every new connection first says what it is (spec §1.2): `hello` opens the
    /// session, `fetch` and `put` are side connections of the running session.
    private func accept(_ connection: NWConnection) {
        let intake = Intake(connection: connection, queue: queue)
        intakes.insert(intake)
        intake.start { [weak self, intake] outcome in
            guard let self else { return }
            self.intakes.remove(intake)
            switch outcome {
            case let .rejected(reason, notify):
                self.reject(connection, reason, notify: notify)
            case let .first(message, parser):
                self.route(connection, message, parser)
            }
        }
    }

    private func reject(_ connection: NWConnection, _ reason: String, notify: Bool) {
        output.log("rejected a connection: \(reason)")
        output.emit(.rejected(reason: reason))
        if notify {
            connection.send(content: Data(Message.error(reason).encoded()),
                            completion: .contentProcessed { _ in connection.cancel() })
            queue.asyncAfter(deadline: .now() + 1) { connection.cancel() }
        } else {
            connection.cancel()
        }
    }

    private func route(_ connection: NWConnection, _ message: Message, _ parser: MessageParser) {
        switch message {
        case let .hello(token, bundleID, _, _, _, _):
            let name: String?
            var probe = false
            if case let .hostPort(_, port) = connection.endpoint {
                name = peerNames[port.rawValue]
                if let at = probePorts.firstIndex(of: port.rawValue) {
                    probePorts.remove(at: at)
                    probe = true
                }
            } else {
                name = nil
            }
            if let old = session {
                // Only a hello that would itself be accepted takes over; any other leaves the running session alone (R4).
                if case let .failure(error) = checkHello(token: token, bundleID: bundleID, expected: options.token,
                                                         bound: options.app) {
                    reject(connection, "\(error)", notify: true)
                    return
                }
                // A probe only looks while nobody is looking: it never takes a session over.
                if probe {
                    reject(connection, "busy", notify: true)
                    return
                }
                // Ends now, on this queue: its onEnd clears `session` and its side connections before the new one
                // exists. One whose own hello failed is already ending with that reason; its onEnd leaves the new one be.
                if old.started { old.takeOver(by: name) }
            }
            let newSession = Session(connection: connection, token: options.token, boundApp: options.app,
                                     peerName: name, quiet: probe, output: output, queue: queue) { [weak self] ended, reason, started in
                guard let self else { return }
                if started {
                    self.output.log("session ended: \(reason)")
                    self.output.emit(.sessionEnded(reason: reason))
                } else {
                    self.output.log("rejected a connection: \(reason)")
                    self.output.emit(.rejected(reason: reason))
                }
                // A session that is no longer the current one must not clear its successor or cut its side links.
                guard self.session === ended else { return }
                self.session = nil
                // Side connections belong to the session: drop them so their slots and the store are freed.
                for side in Array(self.sides.values) { side.abort() }
            }
            session = newSession
            newSession.start(first: message, parser: parser)
        case .fetch, .put:
            var key: ObjectIdentifier?
            let side = SideConnection(connection: connection, parser: parser, first: message, token: options.token,
                                      slots: sideSlots, transfers: session?.transfers, output: output,
                                      queue: queue) { [weak self] in
                if let key { self?.sides[key] = nil }
            }
            key = ObjectIdentifier(side)
            sides[ObjectIdentifier(side)] = side
            side.start()
        default:
            reject(connection, "first message must be hello, fetch or put", notify: true)
        }
    }
}

/// Reads a new connection's first message; a connection that says nothing for 5 s is dropped.
final class Intake: Hashable {
    enum Outcome {
        case first(Message, MessageParser)
        case rejected(String, notify: Bool)
    }

    private let connection: NWConnection
    private let queue: DispatchQueue
    private var parser = MessageParser()
    private var done = false
    private var onOutcome: ((Outcome) -> Void)?

    init(connection: NWConnection, queue: DispatchQueue) {
        self.connection = connection
        self.queue = queue
    }

    static func == (a: Intake, b: Intake) -> Bool { a === b }
    func hash(into hasher: inout Hasher) { hasher.combine(ObjectIdentifier(self)) }

    func start(_ onOutcome: @escaping (Outcome) -> Void) {
        self.onOutcome = onOutcome
        connection.start(queue: queue)
        receive()
        // A client that connects and says nothing must not hold a connection open.
        queue.asyncAfter(deadline: .now() + 5) { [weak self] in
            self?.finish(.rejected("no hello received", notify: true))
        }
    }

    private func finish(_ outcome: Outcome) {
        guard !done else { return }
        done = true
        let callback = onOutcome
        onOutcome = nil
        callback?(outcome)
    }

    private func receive() {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, isComplete, error in
            guard let self, !self.done else { return }
            if let data, !data.isEmpty {
                self.parser.append([UInt8](data))
                do {
                    if let message = try self.parser.next() {
                        self.finish(.first(message, self.parser))
                        return
                    }
                } catch let mismatch as ProtocolVersionMismatch {
                    self.finish(.rejected(mismatch.description, notify: true))
                    return
                } catch {
                    self.finish(.rejected("bad data from client: \(describe(error))", notify: true))
                    return
                }
            }
            if let error {
                self.finish(.rejected("connection error: \(error.localizedDescription)", notify: false))
            } else if isComplete {
                self.finish(.rejected("client disconnected", notify: false))
            } else {
                self.receive()
            }
        }
    }
}

/// One connected client. All state is touched only on `queue`, except the
/// pixel conversion, which runs on the capture queue, and window polling,
/// which runs on `trackerQueue`.
final class Session {
    private let connection: NWConnection
    private let token: String
    private let boundApp: String?
    /// The device name rapp-service announced for this connection, if any.
    private let peerName: String?
    /// A probe's session (stdin `probe`): the app is not launched, raised or asked to reopen a window.
    private let quiet: Bool
    private let output: WorkerOutput
    private let queue: DispatchQueue
    private let trackerQueue = DispatchQueue(label: "rapp.windows")
    /// Menu-bar reads and presses (spec §3.5), so a large menu never delays the window poll.
    private let menuQueue = DispatchQueue(label: "rapp.menus")
    /// Called once with this session, the reason, and whether the session had started (a valid Hello).
    private let onEnd: (Session, String, Bool) -> Void
    /// Held from a valid hello to `end`, so A doesn't idle-lock under B (todo P1).
    private lazy var awake = PowerHold.stayAwake { [output] in output.log($0) }

    private var parser = MessageParser()
    private var greeted = false
    /// Holds input back while another device operates A, and paces the `input` reports (R7, R8).
    private var yield = InputYield()
    /// The device that last made this session wait.
    private var yieldedBy = ""
    /// When B was last told input landed on rApp's own window.
    private var rappNoticeAt: TimeInterval = -.infinity
    /// Sends the trailing `input` report the pacing held back.
    private var inputTimer: DispatchSourceTimer?
    private(set) var started = false
    private var ended = false
    /// `fail()` was called: the session is on its way out and its input must not reach anyone (no yield).
    private var failing = false
    /// Guards `sampleMode`, `latest` and `latestSeq`, which the capture
    /// queue reads; everything else in a session lives on `queue`.
    private let sampleLock = NSLock()
    private var sampleMode = Mode.gray4
    /// The newest captured picture and the region it shows, kept so a mode
    /// switch can redraw at once: ScreenCaptureKit sends nothing new while
    /// the windows are still.
    private var latest: (buffer: CVPixelBuffer, region: CanvasRect)?
    private var latestSeq = 0
    private var newestSubmittedSeq = 0
    private var fps = 15
    private var density: Float = 2
    /// Acks, slicing and the saving level; session queue only. Created by the hello.
    private var paced: PacedSender?
    /// What B asked for last: the ceiling. While saving, the actual stream is below it (`SaveLadder`).
    private var requestedMode = Mode.gray4
    private var requestedDensity: Float = 2
    private var requestedFps = 15
    private var capture: WindowCapture?
    private var app: NSRunningApplication?
    private var injector: InputInjector?
    private var timer: DispatchSourceTimer?
    private var settleTimer: DispatchSourceTimer?
    private var pollTimer: DispatchSourceTimer?
    /// Set when the app session was opened while A is locked: `ready` is already sent with this canvas size.
    private var announced: CGSize?
    /// Polls A's lock state (1 s) until it unlocks, then starts capture; session queue only.
    private var lockWaitTimer: DispatchSourceTimer?
    /// Clipboard history and uploads, from the moment capture is ready until the session ends.
    private(set) var transfers: TransferStore?
    private(set) var clipWatcher: ClipboardWatcher?
    /// Set once Ready is sent.
    private var inputWatcher: InputSourceWatcher?
    private var sentInputSource: InputSourceState?
    private var paster: Paster?
    /// The text held for the right-click menu's 「粘贴」 (SF-261212-06) and when it is written.
    private var menuHold = MenuPasteHold()
    /// While a menu paste's text is being written: the messages that arrived meanwhile, in order. The left press
    /// waits for the write, and everything after it waits behind it (nil: not waiting).
    private var deferred: [Message]?
    /// UTF-8 sizes of inline text pastes not yet answered, by seq (an uploaded item was reported by its put).
    private var inlinePastes: [UInt32: Int] = [:]

    /// The menu bar last sent; picks are checked against it.
    private var menuBar: [MenuItem]?
    private var pendingMenuRead: DispatchWorkItem?
    private var focusedWindow: UInt32?
    /// B's focus bit (v12) and its session; nil unless the bit is on, a desktop session is not, and the app is known (F5).
    private var requestedFocus = false
    private var focusSession: FocusSession?

    /// The state rules engine (app sessions, from capture ready), and rules that arrived before it.
    /// Guarded by `sampleLock`: the capture queue reads it.
    private var appState: AppStateWatcher?
    private var pendingRules: String?

    /// A desktop session (`desktop:` or `desktop:<id>`): the whole display, no app.
    private var desktop = false
    /// The `covered` notices sent (v13): throttled per owner, and what `dismissCover` may close.
    private var coverNotices = CoverNotices()
    /// When this session last pressed, typed or picked on A (uptime); an app that comes to the front
    /// soon after is one the input opened (v13 `appOpened`).
    private var lastInputAt: TimeInterval?
    /// NSWorkspace's activation observer; app sessions only.
    private var activationObserver: NSObjectProtocol?
    /// Whether A's focus is in a password field (v13); from ready until the end.
    private var secureWatcher: SecureFocusWatcher?
    /// The lock state last sent (every session, v10); nil before ready.
    private var sentLocked: Bool?
    /// A password is being typed at the lock screen; another unlock waits for it.
    private var unlocking = false
    /// Whether this login session is on the screen (multi-account §4.1), as last looked; from the hello until the end.
    private var console: ConsoleWatcher?
    private var onScreen = true
    /// When this session last went on or off the screen (uptime), and how many captures were restarted since.
    private var consoleChangedAt: TimeInterval?
    private var captureRestarts = 0

    /// The window table last sent; input and window commands are checked against it.
    private var table: [WindowInfo] = []
    /// The capture region last asked for (canvas points).
    private var region: CanvasRect?
    /// The part of a window B shows (setView); nil captures the whole region.
    private var view: (window: UInt32, rect: CanvasRect)?
    /// The canvas display in global points.
    private var display = CGRect.zero

    /// What else is sent while B has paused the pictures (v15): see `PauseOutbox`.
    private var outbox = PauseOutbox()

    private var bytesThisSecond = 0
    private var framesThisSecond = 0
    private var lastWidth = 0
    private var lastHeight = 0

    init(connection: NWConnection, token: String, boundApp: String?, peerName: String?, quiet: Bool = false,
         output: WorkerOutput, queue: DispatchQueue, onEnd: @escaping (Session, String, Bool) -> Void) {
        self.connection = connection
        self.token = token
        self.boundApp = boundApp
        self.peerName = peerName
        self.quiet = quiet
        self.output = output
        self.queue = queue
        self.onEnd = onEnd
    }

    /// Takes over a connection whose first message (a `hello`) and any bytes after it are already read.
    func start(first: Message, parser: MessageParser) {
        connection.stateUpdateHandler = { [weak self] state in
            switch state {
            case let .failed(error): self?.end("connection failed: \(error.localizedDescription)")
            case .cancelled: self?.end("connection closed")
            default: break
            }
        }
        self.parser = parser
        handle(first)
        if ended { return }
        if !drain() { return }
        receive()
    }

    /// Handles every complete message buffered; false when the session ended.
    private func drain() -> Bool {
        do {
            while let message = try parser.next() {
                handle(message)
                if ended { return false }
            }
        } catch let mismatch as ProtocolVersionMismatch {
            fail(mismatch.description)
            return false
        } catch {
            fail("bad data from client: \(describe(error))")
            return false
        }
        return true
    }

    // MARK: Receiving

    private func receive() {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, isComplete, error in
            guard let self, !self.ended else { return }
            if let data, !data.isEmpty {
                self.parser.append([UInt8](data))
                if !self.drain() { return }
            }
            if let error {
                self.end("connection error: \(error.localizedDescription)")
            } else if isComplete {
                self.end("client disconnected")
            } else {
                self.receive()
            }
        }
    }

    private func handle(_ message: Message) {
        if deferred != nil { deferred?.append(message); return }
        process(message)
    }

    private func process(_ message: Message) {
        // Every command from B passes one gate; only input can be held back (R7).
        switch message {
        case .text, .key, .mouse, .scroll, .paste, .clipSet, .clipHold, .focus, .menuPick, .setStream, .setView, .resize, .move, .close, .selectInput, .unlock, .dismissCover:
            guard started, !failing, admit(message) else { return }
        default:
            break
        }
        switch message {
        case let .hello(clientToken, bundleID, mode, fps, density, _):
            guard !greeted else { fail("unexpected hello"); return }
            greeted = true
            let app: String
            switch checkHello(token: clientToken, bundleID: bundleID, expected: token, bound: boundApp) {
            case let .success(resolved): app = resolved
            case let .failure(error): fail(error.description); return
            }
            sampleLock.withLock { sampleMode = mode }
            self.fps = Int(fps)
            self.density = density
            requestedMode = mode
            requestedDensity = density
            requestedFps = Int(fps)
            makePacedSender(mode: mode, fps: Int(fps))
            paced?.setSteps(SaveLadder.steps(ceiling: ceiling))
            started = true
            if relaying { output.log("stay-awake ignored: input is relayed") } else { awake.begin() }
            startInputTimer()
            startConsole()
            output.log("client connected: \(app), \(streamDescription(mode))" + (peerName.map { ", from \($0)" } ?? ""))
            output.emit(.sessionStarted(client: clientDescription, mode: mode, fps: Int(fps)))
            if let target = desktopTarget(app) { startDesktop(target) } else { startCapture(bundleID: app) }
        case .text, .key, .mouse, .scroll:
            if let text = menuPasteText(for: message), let paster {
                // Paste recognised under this left press: the clipboard holds the text before the press goes in.
                writeThenInject(text, message, paster: paster)
                return
            }
            inject(message)
        case let .setStream(mode, fps, density, pinned, focus):
            requestedFocus = focus
            syncFocus()
            requestedMode = mode
            requestedDensity = density
            // fps 0 pauses (v15) and keeps the ceiling's rate: the saving ladder never sees 0.
            // Before setPinned/setSteps: their levelChanged must use the new ceiling.
            if fps > 0 { requestedFps = Int(fps) }
            // Pinned (automatic saving off) goes back to the ceiling at once.
            paced?.setPinned(pinned)
            paced?.setSteps(SaveLadder.steps(ceiling: ceiling))
            applyLevel(paced?.level ?? 0)
            setPaused(fps == 0)
        case let .ping(seq):
            // Answered at once: B measures the whole path with it (spec §6.1).
            send(.pong(seq))
        // Window commands naming a window no longer in the table are dropped,
        // not errors: B may not have seen the newest table yet (spec §2.4).
        case let .resize(id, width, height):
            guard let window = decoratedWindow(id), window.resizable else { return }
            resize(window, content: CGSize(width: Int(width), height: Int(height)))
        case let .focus(id):
            guard let app, let window = table.first(where: { $0.id == id }) else { return }
            app.activate()
            WindowResizer.bringToFront(pid: app.processIdentifier,
                                       frame: window.kind.isDecorated ? window.globalFrame(display: display) : nil)
        case let .close(id):
            guard let app, let window = decoratedWindow(id) else { return }
            _ = WindowResizer.close(pid: app.processIdentifier, frame: window.globalFrame(display: display))
        case let .move(id, x, y):
            guard let app, let window = decoratedWindow(id) else { return }
            // Never off A's display: the window would leave the table and B could not move it back.
            let canvas = clampedWindowOrigin(CGPoint(x: CGFloat(x), y: CGFloat(y)),
                                             size: CGSize(width: CGFloat(window.rect.w), height: CGFloat(window.rect.h)),
                                             titleBar: CGFloat(window.titleBar), canvas: display.size)
            let origin = CGPoint(x: display.minX + canvas.x, y: display.minY + canvas.y)
            if !WindowResizer.move(pid: app.processIdentifier, frame: window.globalFrame(display: display), to: origin) {
                output.log("could not move a window (the app may not allow it)")
            }
        case let .menuPick(path):
            // A pick of an item B shows but A no longer has is dropped, like a stale window id.
            guard let app, let menuBar, let item = menuItem(at: path, in: menuBar),
                  item.enabled, !item.separator, item.children.isEmpty,
                  let titles = menuTitles(at: path, in: menuBar) else {
                output.log("dropped a pick of a menu item A no longer has")
                return
            }
            let pid = app.processIdentifier
            lastInputAt = ProcessInfo.processInfo.systemUptime
            menuQueue.async { [output] in
                // Pressed only if A's titles along the path are still what B showed.
                if !MenuBarReader.press(pid: pid, path: path, titles: titles) {
                    output.log("could not press a menu item (A's menus changed or the press failed)")
                }
            }
            // Picks usually change the menus (a new window, a toggled check mark).
            scheduleMenuRead(after: 1)
        case let .paste(seq, source), let .clipSet(seq, source):
            let writeOnly: Bool
            if case .clipSet = message { writeOnly = true } else { writeOnly = false }
            guard let paster else {
                // A desktop session on another screen has no clipboard; B must not wait for an answer.
                if desktop {
                    send(.pasted(seq: seq, error: "no clipboard on this screen"))
                } else if announced != nil && capture == nil {
                    // Waiting for the unlock: the app is not attached yet, but B still waits for this answer.
                    send(.pasted(seq: seq, error: "远程电脑已锁屏，解锁后再发送"))
                }
                return
            }
            if case let .text(text) = source { inlinePastes[seq] = text.utf8.count }
            if !writeOnly { focusSession?.input(message) }
            paster.paste(seq: seq, source, writeOnly: writeOnly)
        case let .clipHold(text):
            // Held in memory only: nothing is written until a left press lands on a paste menu item.
            menuHold.received(text, hasClipboard: paster != nil, now: ProcessInfo.processInfo.systemUptime)
        case let .selectInput(id):
            selectInput(id)

        case let .frameAck(processingMs):
            paced?.ack(processingMs: processingMs)
        case let .unlock(password):
            unlock(password)
        case let .dismissCover(id):
            dismissCover(id)
        case let .setView(window, rect):
            view = viewFor(window: window, rect: rect)
            applyRegion(table)
        case let .stateRules(json):
            // Not an input, so no `admit`. Desktop sessions have no app to read.
            guard !desktop else { break }
            if let watcher = sampleLock.withLock({ appState }) { watcher.setRules(json) } else { pendingRules = json }
        case .ready, .error, .frame, .windows, .menuBar, .clip, .pasted, .fetch, .put, .transferStart, .chunk, .inputBlocked, .weak,
             .inputSource, .pong, .saving, .screenLocked, .focusRegion, .covered, .appOpened, .secureFocus, .changed, .appState:
            fail("unexpected message from client")
        }
    }

    /// Closes the window of a `covered` this session reported as dismissable; anything else is dropped.
    /// The owner is judged again now: a pid reused by a security prompt is never closed.
    private func dismissCover(_ id: UInt32) {
        let pid = pid_t(bitPattern: id)
        guard injector != nil, let point = coverNotices.dismissPoint(pid: pid) else {
            output.log("dismiss dropped: no such cover")
            return
        }
        coverNotices.forget(pid: pid)
        let owner = NSRunningApplication(processIdentifier: pid)
        guard let owner, coverDismissable(bundleID: owner.bundleIdentifier, regular: owner.activationPolicy == .regular)
        else {
            output.log("dismiss dropped: the cover may not be closed")
            return
        }
        let name = owner.localizedName ?? "pid \(pid)"
        menuQueue.async { [output] in
            if let done = CoverCloser.close(pid: pid, at: point) {
                output.log("closed the cover of \(name): \(done)")
            } else {
                output.log("could not close the cover of \(name)")
            }
        }
    }

    /// A press was dropped under `pid`'s window: tells B once per owner per few seconds (v13), with
    /// whether `dismissCover` may close it.
    private func covered(pid: pid_t, name: String, at point: CGPoint) {
        guard !ended, coverNotices.shouldSend(pid: pid, at: ProcessInfo.processInfo.systemUptime) else { return }
        let owner = NSRunningApplication(processIdentifier: pid)
        let bundle = owner?.bundleIdentifier ?? ""
        let dismissable = coverDismissable(bundleID: bundle, regular: owner?.activationPolicy == .regular)
        coverNotices.reported(pid: pid, dismissable: dismissable, at: point)
        send(.covered(id: UInt32(bitPattern: pid), name: owner?.localizedName ?? name, bundleID: bundle,
                      dismissable: dismissable))
    }

    /// Input dropped on rApp's own window (SF-261213-08): B is told, at most once a second.
    private func rappRefused() {
        let now = ProcessInfo.processInfo.systemUptime
        guard !ended, now - rappNoticeAt >= 1 else { return }
        rappNoticeAt = now
        output.emit(.inputBlocked(by: rappInputBlocked))
        send(.inputBlocked(by: rappInputBlocked))
    }

    /// Another app became frontmost: if it came right after this session's input, B is told it opened.
    private func activated(_ other: NSRunningApplication) {
        guard !ended, let app else { return }
        let since = lastInputAt.map { ProcessInfo.processInfo.systemUptime - $0 }
        guard appOpenedWorthTelling(bundleID: other.bundleIdentifier, pid: other.processIdentifier,
                                    regular: other.activationPolicy == .regular, sessionPID: app.processIdentifier,
                                    ownPID: ProcessInfo.processInfo.processIdentifier, sinceInput: since),
              let bundle = other.bundleIdentifier else { return }
        // Once per input: a second activation from the same press is not news.
        lastInputAt = nil
        let name = other.localizedName ?? bundle
        output.log("\(name) came to the front after input")
        send(.appOpened(bundleID: bundle, name: name))
    }

    /// From ready on: dropped presses, other apps' activations (app sessions) and password-field focus.
    private func startHints(app: NSRunningApplication?) {
        injector?.onCovered = { [weak self] pid, name, point in self?.covered(pid: pid, name: name, at: point) }
        injector?.onRapp = { [weak self] in self?.rappRefused() }
        if app != nil {
            activationObserver = NSWorkspace.shared.notificationCenter.addObserver(
                forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: nil
            ) { [weak self] note in
                guard let other = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication else { return }
                self?.queue.async { self?.activated(other) }
            }
        }
        secureWatcher = SecureFocusWatcher(pid: app?.processIdentifier) { [weak self] secure in
            self?.queue.async {
                guard let self, !self.ended else { return }
                self.output.log(secure ? "focus is in a password field" : "focus left the password field")
                self.send(.secureFocus(secure))
            }
        }
    }

    // MARK: Another account on the screen (multi-account §4)

    /// Follows the screen for the whole session, for the log: input goes on either way (multi-account phase 2);
    /// unlock and lock read the screen themselves when they act.
    private func startConsole() {
        let watcher = ConsoleWatcher(queue: queue) { [weak self] here in self?.consoleLooked(here) }
        console = watcher
        watcher.start()
    }

    private func consoleLooked(_ here: Bool) {
        guard !ended, !failing, here != onScreen else { return }
        onScreen = here
        consoleChangedAt = ProcessInfo.processInfo.systemUptime
        captureRestarts = 0
        output.log(here ? "session is on the screen" : "session left the screen")
    }

    /// The capture stopped without being asked. Right around an account switch it is started again (the watcher can
    /// see the switch a moment after the stream stops, so this looks 2 s later); otherwise the session ends.
    private func captureStopped(_ reason: String) {
        guard !ended, !failing else { return }
        queue.asyncAfter(deadline: .now() + 2) { [weak self] in
            guard let self, !self.ended, !self.failing else { return }
            guard let capture = self.capture,
                  restartsCapture(changedAt: self.consoleChangedAt, now: ProcessInfo.processInfo.systemUptime,
                                  restarts: self.captureRestarts) else {
                self.fail("capture stopped: \(reason)")
                return
            }
            self.captureRestarts += 1
            self.output.log("capture stopped as the screen switched (\(reason)); starting it again")
            Task { [weak self] in
                do {
                    try await capture.restart()
                } catch {
                    self?.queue.async { self?.fail("capture stopped: \(reason)") }
                }
            }
        }
    }

    /// A text, key, mouse or scroll message goes to A.
    private func inject(_ message: Message) {
        if message.opensThings { lastInputAt = ProcessInfo.processInfo.systemUptime }
        injector?.handle(message, table: table)
        focusSession?.input(message)
        // Enabled items and check marks follow what the input did (a selection, an edit).
        if message.mayChangeMenus, menuBar != nil { scheduleMenuRead(after: 0.5) }
    }

    // MARK: The right-click menu's 「粘贴」 (SF-261212-06)

    /// Runs the hold for one input message: a key press (or typed text) drops it; a mouse press may return the text to
    /// write before that press goes in.
    private func menuPasteText(for message: Message) -> String? {
        switch message {
        case .key(_, _, true), .text:
            menuHold.keyDown()
            return nil
        case let .mouse(.down, button, window, x, y, _):
            guard menuHold.holding else { return nil }
            return menuHold.mouseDown(button, now: ProcessInfo.processInfo.systemUptime) { [table, injector] in
                guard let point = injector?.globalPoint(window: window, x: x, y: y, table: table) else { return false }
                return PasteMenuItem.at(point)
            }
        default:
            return nil
        }
    }

    /// Writes `text` as `clipSet` does (no answer), then injects `press`; what arrives meanwhile waits, in order.
    /// At most 1 s: a write that never finishes lets the press go anyway.
    private func writeThenInject(_ text: String, _ press: Message, paster: Paster) {
        deferred = []
        var resumed = false
        let resume: () -> Void = { [weak self] in
            guard let self, !resumed else { return }
            resumed = true
            guard !self.ended else { return }
            self.output.emit(.transfer(dir: .bToA, kind: .text, bytes: UInt64(text.utf8.count), name: nil))
            self.inject(press)
            self.resumeDeferred()
        }
        paster.write(text, done: resume)
        queue.asyncAfter(deadline: .now() + 1) { [weak self] in
            guard let self, !resumed else { return }
            self.output.log("menu paste: the clipboard write took too long; the press goes anyway")
            resume()
        }
    }

    /// Handles what waited behind a menu paste's write, in order; stops again if one of them waits too.
    private func resumeDeferred() {
        var list = deferred ?? []
        deferred = nil
        while !list.isEmpty, !ended {
            process(list.removeFirst())
            if deferred != nil {
                deferred = list + (deferred ?? [])
                return
            }
        }
    }

    // MARK: Yielding to other devices

    /// Whether `message` goes ahead; reports this session's input and tells B when its input waits.
    private func admit(_ message: Message) -> Bool {
        switch yield.admit(message, at: ProcessInfo.processInfo.systemUptime) {
        case let .pass(report):
            if report { output.emit(.input) }
            return true
        case let .drop(notify):
            if let by = notify {
                output.emit(.inputBlocked(by: by))
                send(.inputBlocked(by: by))
            }
            // B waits for every paste's answer before sending the next piece.
            switch message {
            case let .paste(seq, _), let .clipSet(seq, _): send(.pasted(seq: seq, error: inputBlockedNotice(by: yieldedBy)))
            default: break
            }
            return false
        }
    }

    /// Another device operated A just now.
    func yielded(to by: String) {
        guard !ended else { return }
        yieldedBy = by
        yield.yielded(to: by, at: ProcessInfo.processInfo.systemUptime)
    }

    private func startInputTimer() {
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + inputReportEvery, repeating: inputReportEvery)
        timer.setEventHandler { [weak self] in
            guard let self, !self.ended else { return }
            if self.yield.tick(at: ProcessInfo.processInfo.systemUptime) { self.output.emit(.input) }
        }
        timer.resume()
        inputTimer = timer
    }

    private func decoratedWindow(_ id: UInt32) -> WindowInfo? {
        table.first { $0.id == id && $0.kind.isDecorated }
    }

    /// The client's address as `ip:port`.
    private var clientDescription: String {
        if case let .hostPort(host, port) = connection.endpoint { return "\(host):\(port)" }
        return "\(connection.endpoint)"
    }

    // MARK: Capture

    /// Name shown to B before a window exists: the running app, else the bundle's display name, else the ID.
    private func appDisplayName(bundleID: String) -> String {
        if let name = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first?.localizedName {
            return name
        }
        if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID) {
            return FileManager.default.displayName(atPath: url.path)
        }
        return bundleID
    }

    /// A is locked at session start: announce the display the app's window is on (the main one when the
    /// app has no window yet), tell B, and wait for the unlock.
    private func waitForUnlock(bundleID: String) {
        let onApp = lockedAppDisplay(bundleID: bundleID)
        let size = (onApp ?? CGDisplayBounds(CGMainDisplayID())).size
        announced = size
        output.log("A is locked at start; waiting for unlock (canvas: \(onApp == nil ? "main display" : "the app's display"))")
        send(.ready(appName: windowTitle("", appName: appDisplayName(bundleID: bundleID)),
                    width: UInt16(clamping: Int(size.width.rounded())),
                    height: UInt16(clamping: Int(size.height.rounded()))))
        sendLocked()
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 1, repeating: 1.0)
        timer.setEventHandler { [weak self] in
            guard let self, !self.ended, !self.failing else { return }
            self.sendLocked()
            guard !Console.lockedHere() else { return }
            self.lockWaitTimer?.cancel()
            self.lockWaitTimer = nil
            self.startCapture(bundleID: bundleID)
        }
        timer.resume()
        lockWaitTimer = timer
    }

    private func startCapture(bundleID: String) {
        if announced == nil, Console.lockedHere() {
            waitForUnlock(bundleID: bundleID)
            return
        }
        let (fps, density, quiet) = (self.fps, Double(self.density), self.quiet)
        let trackerQueue = self.trackerQueue
        Task { [weak self] in
            do {
                let found = try await WindowCapture.find(bundleID: bundleID, quiet: quiet)
                let display = found.display.frame
                let tracker = WindowTracker(pid: found.app.processIdentifier, appName: found.app.localizedName,
                                            display: display)
                let table = trackerQueue.sync { tracker.poll() }
                // Before the first poll lists it, the found window alone is the region.
                let start = CanvasRect(x: Float(found.window.frame.minX - display.minX),
                                       y: Float(found.window.frame.minY - display.minY),
                                       w: Float(found.window.frame.width), h: Float(found.window.frame.height))
                let region = captureRegion(windows: table, display: display.size)
                    ?? captureRegion(windows: [WindowInfo(id: 1, parent: 0, kind: .normal, resizable: false, focused: false,
                                                          rect: start, titleBar: 0, title: "")],
                                     display: display.size)
                    ?? CanvasRect(x: 0, y: 0, w: Float(display.width), h: Float(display.height))
                guard let self else { return }
                let capture = WindowCapture(
                    found: found, region: region, fps: fps, density: density,
                    onFrame: { [weak self] pixelBuffer, frameRegion in self?.frameArrived(pixelBuffer, region: frameRegion) },
                    onStopped: { [weak self] reason in
                        self?.queue.async { self?.captureStopped(reason) }
                    })
                // Announce the canvas and the windows before the first frame can be sent.
                self.queue.async {
                    self.captureReady(capture, app: found.app, tracker: tracker, table: table, region: region)
                }
                try await capture.start()
            } catch {
                guard let self else { return }
                self.queue.async { self.fail(describe(error)) }
            }
        }
    }

    private func captureReady(_ capture: WindowCapture, app: NSRunningApplication, tracker: WindowTracker,
                              table: [WindowInfo], region: CanvasRect) {
        guard !ended else {
            capture.stop()
            return
        }
        if let announced, capture.displayFrame.size != announced {
            capture.stop()
            fail("解锁后，应用窗口在另一块屏幕上；请重新打开")
            return
        }
        // rApp never streams its own window to be worked (SF-261213-08), whatever its bundle id says.
        if InputInjector.isRapp(app.processIdentifier) {
            capture.stop()
            fail(RappSelf.refusal)
            return
        }
        self.capture = capture
        self.app = app
        self.display = capture.displayFrame
        self.region = region
        // A SetStream that arrived while the window was being found is applied now (a pause too).
        updateCapture(capture)
        injector = InputInjector(app: app, display: display, log: { [output] in output.log($0) })
        if announced == nil {
            send(.ready(appName: windowTitle("", appName: app.localizedName),
                        width: UInt16(clamping: Int(display.width.rounded())),
                        height: UInt16(clamping: Int(display.height.rounded()))))
        }
        if !desktop {
            let watcher = AppStateWatcher(app: app, text: VisionText(),
                                          latest: { [weak self] in self?.sampleLock.withLock { self?.latest.map { ($0.buffer, $0.region) } } ?? nil },
                                          send: { [weak self] m in self?.queue.async { guard let self, !self.ended else { return }; self.send(m) } },
                                          log: { [output] in output.log($0) })
            sampleLock.withLock { appState = watcher }
            if let rules = pendingRules { watcher.setRules(rules) }
            pendingRules = nil
        }
        tableChanged(table)
        syncFocus()
        scheduleMenuRead(after: 0)
        startClipboard(app: app)
        startInputSource()
        startHints(app: app)
        sendLocked()
        startTimers()

        // Windows are looked up 10 times a second (spec §3.2), off the session queue.
        let poll = DispatchSource.makeTimerSource(queue: trackerQueue)
        poll.schedule(deadline: .now() + 0.1, repeating: 0.1)
        poll.setEventHandler { [weak self] in
            let next = tracker.poll()
            self?.queue.async { self?.tableChanged(next) }
        }
        poll.resume()
        pollTimer = poll
    }

    /// The 1 s tick and the 300 ms settle check, for app and desktop sessions alike.
    private func startTimers() {
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 1, repeating: 1.0)
        timer.setEventHandler { [weak self] in self?.tick() }
        timer.resume()
        self.timer = timer

        // A canvas left inexact by raw-pixel matches is corrected after 300 ms of calm; checked 10 times a second.
        let settle = DispatchSource.makeTimerSource(queue: queue)
        settle.schedule(deadline: .now() + 0.1, repeating: 0.1)
        settle.setEventHandler { [weak self] in
            guard let self, !self.ended else { return }
            self.paced?.settleIfIdle()
        }
        settle.resume()
        self.settleTimer = settle
    }

    // MARK: Desktop sessions

    /// The whole display `target` names: one fixed window the size of the display, no menus.
    private func startDesktop(_ target: DesktopTarget) {
        desktop = true
        let (fps, density) = (self.fps, Double(self.density))
        Task { [weak self] in
            do {
                let (scDisplay, info, number) = try await WindowCapture.findDisplay(target)
                guard let self else { return }
                let frame = scDisplay.frame
                let region = CanvasRect(x: 0, y: 0, w: Float(frame.width), h: Float(frame.height))
                let capture = WindowCapture(
                    display: scDisplay, region: region, fps: fps, density: density,
                    onFrame: { [weak self] pixelBuffer, frameRegion in self?.frameArrived(pixelBuffer, region: frameRegion) },
                    onStopped: { [weak self] reason in
                        self?.queue.async { self?.captureStopped(reason) }
                    })
                let title = desktopTitle(computer: Host.current().localizedName ?? "", number: number)
                self.queue.async { self.desktopReady(capture, main: info.main, title: title, region: region) }
                try await capture.start()
            } catch {
                guard let self else { return }
                self.queue.async { self.fail(describe(error)) }
            }
        }
    }

    private func desktopReady(_ capture: WindowCapture, main: Bool, title: String, region: CanvasRect) {
        guard !ended else {
            capture.stop()
            return
        }
        self.capture = capture
        self.display = capture.displayFrame
        self.region = region
        updateCapture(capture)
        injector = InputInjector(app: nil, display: display, log: { [output] in output.log($0) })
        let width = UInt16(clamping: Int(display.width.rounded())), height = UInt16(clamping: Int(display.height.rounded()))
        send(.ready(appName: title, width: width, height: height))
        table = desktopTable(width: Double(width), height: Double(height), title: title)
        send(.windows(table))
        // One clipboard for the Mac: only the main screen's session carries it.
        if main { startClipboard(app: nil) }
        startInputSource()
        startHints(app: nil)
        sendLocked()
        startTimers()
    }

    /// Sends A's lock state if it changed since the last send (at ready, then every tick).
    private func sendLocked() {
        guard !ended, !failing else { return }
        // Off the screen a session may say it is locked too, with no lock screen of its own: not locked here.
        let locked = Console.lockedHere()
        guard locked != sentLocked else { return }
        sentLocked = locked
        focusSession?.locked(locked)
        output.log(locked ? "A is locked" : "A is unlocked")
        send(.screenLocked(locked))
    }

    /// Types B's password at the lock screen; dropped (and B told A's state again) when A is not locked.
    private func unlock(_ password: String) {
        guard !relaying else {
            output.log("unlock ignored: input is relayed")
            return
        }
        guard injector != nil || announced != nil && capture == nil else { return }
        guard Console.lockedHere() else {
            output.log("unlock dropped: A is not locked")
            sentLocked = false
            send(.screenLocked(false))
            return
        }
        guard !unlocking else {
            output.log("unlock dropped: already typing")
            return
        }
        unlocking = true
        output.log("typing the unlock password")
        output.emit(.unlock)
        // The password field is on the main display, whichever screen this session shows.
        let main = CGDisplayBounds(CGMainDisplayID())
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            // One typist at a time across sessions: a second holder finds A already unlocked and types nothing.
            let lockFile = DataPaths.unlockLockFile(home: FileManager.default.homeDirectoryForCurrentUser)
            // Hold the lock until macOS has finished verifying, so the next typist sees the settled state.
            let typeAndSettle = {
                UnlockTyper.type(password, display: main)
                waitUntilUnlocked(isLocked: { Console.lockedHere() },
                                  sleep: { Thread.sleep(forTimeInterval: $0) })
            }
            do {
                try FileLock.exclusive(at: lockFile, typeAndSettle)
            } catch {
                self?.output.log("unlock lock unavailable")
                typeAndSettle()
            }
            self?.queue.async {
                guard let self else { return }
                self.unlocking = false
                self.sendLocked()
            }
        }
    }

    private func startClipboard(app: NSRunningApplication?) {
        let store = ClipStore(changeCount: NSPasteboard.general.changeCount)
        let uploads = DataPaths.currentTransfers()
        transfers = TransferStore(clips: store, uploads: uploads)
        let watcher = ClipboardWatcher(pid: app?.processIdentifier, store: store, queue: queue,
                                       log: { [output] in output.log($0) }) { [weak self] id, info in
            guard let self, !self.ended else { return }
            self.send(.clip(id: id, info))
            // Text goes inline; other kinds are reported when B fetches them.
            if case let .text(text, _) = info {
                self.output.emit(.transfer(dir: .aToB, kind: .text, bytes: UInt64(text.utf8.count), name: nil))
            }
        }
        watcher.start()
        clipWatcher = watcher
        paster = Paster(app: app, queue: queue, transfers: { [weak self] in self?.transfers },
                        watcher: { [weak self] in self?.clipWatcher }, log: { [output] in output.log($0) }) { [weak self] seq, error in
            guard let self, !self.ended else { return }
            self.send(.pasted(seq: seq, error: error))
            if let bytes = self.inlinePastes.removeValue(forKey: seq), error.isEmpty {
                self.output.emit(.transfer(dir: .bToA, kind: .text, bytes: UInt64(bytes), name: nil))
            }
        }
    }

    /// Sends the table if it changed, and follows the windows with the
    /// capture region. An empty table keeps the region (spec §3.2).
    private func tableChanged(_ next: [WindowInfo]) {
        guard !ended, let capture else { return }
        if next != table {
            if next.map(\.id) != table.map(\.id) || next.map(\.kind) != table.map(\.kind) {
                output.log("windows: " + (next.isEmpty ? "none" : next.map { "\($0.kind) \($0.id)" }.joined(separator: ", ")))
            }
            table = next
            // The table first: B clears the focus on a size change, so a focusRegion for the new
            // size must arrive after it.
            send(.windows(next))
            focusSession?.windows(next)
            let main = next.filter { $0.kind == .normal }
                .max(by: { $0.rect.w * $0.rect.h < $1.rect.w * $1.rect.h })?.rect
            sampleLock.withLock { appState }?.setWindow(main)
            let focused = next.first(where: \.focused)?.id
            if focused != focusedWindow {
                focusedWindow = focused
                // Apps change their menus with the focused window (spec §3.5).
                scheduleMenuRead(after: 0.5)
            }
        }
        applyRegion(next)
    }

    /// Follows the view and the windows with the capture region. No encoder reset: each frame
    /// carries its own region and B keeps the decoded picture, so a diff against the previous
    /// frame stays correct; a new pixel size moves the canvas, and only a density change sends a full frame.
    private func applyRegion(_ windows: [WindowInfo]) {
        guard !ended, let capture,
              let new = regionChange(view: view, windows: windows, display: display.size, current: region) else { return }
        region = new
        output.log("region: \(Int(new.x)),\(Int(new.y)) \(Int(new.w))\u{00D7}\(Int(new.h))")
        Task { await capture.setRegion(new) }
    }

    /// Runs on the capture queue.
    private func frameArrived(_ pixelBuffer: CVPixelBuffer, region: CanvasRect) {
        let captured = uptimeSeconds()
        let (mode, seq): (Mode, Int) = sampleLock.withLock {
            latestSeq += 1
            latest = (pixelBuffer, region)
            return (sampleMode, latestSeq)
        }
        sampleLock.withLock { appState }?.offer(pixelBuffer, region: region)
        quantizeAndSubmit(pixelBuffer, region: region, mode: mode, seq: seq, captured: captured, fresh: true)
    }

    /// Quantizes on the calling (non-session) queue, then hands the samples,
    /// tagged with the mode and capture sequence number they came from, to `queue`.
    /// `fresh`: ScreenCaptureKit delivered it, so the picture changed (a mode switch's redraw is not).
    private func quantizeAndSubmit(_ pixelBuffer: CVPixelBuffer, region: CanvasRect, mode: Mode, seq: Int,
                                   captured: TimeInterval, fresh: Bool = false) {
        CVPixelBufferLockBaseAddress(pixelBuffer, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixelBuffer, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(pixelBuffer) else { return }
        let width = CVPixelBufferGetWidth(pixelBuffer), height = CVPixelBufferGetHeight(pixelBuffer)
        let bytesPerRow = CVPixelBufferGetBytesPerRow(pixelBuffer)
        guard width > 0, height > 0, width <= 0xFFFF, height <= 0xFFFF, bytesPerRow >= width * 4,
              ((width + tileSize - 1) / tileSize) * ((height + tileSize - 1) / tileSize) <= 0xFFFF else { return }
        let samples = Quantizer.quantize(bgra: UnsafeRawBufferPointer(start: base, count: bytesPerRow * height),
                                         width: width, height: height, bytesPerRow: bytesPerRow, mode: mode)
        // Two-tone modes also get the raw pixels (the buffer is reused by capture, so copy the rows out tightly).
        var raw: [UInt8]?
        if mode == .duogray || mode == .duocolor {
            let rowBytes = width * 4
            raw = [UInt8](unsafeUninitializedCapacity: rowBytes * height) { buf, count in
                for y in 0..<height {
                    memcpy(buf.baseAddress! + y * rowBytes, base + y * bytesPerRow, rowBytes)
                }
                count = rowBytes * height
            }
        }
        queue.async { [weak self] in
            self?.submit(samples: samples, raw: raw, width: width, height: height, region: region, mode: mode, seq: seq,
                         captured: captured, fresh: fresh)
        }
    }

    /// The paced sender keeps only the newest offered frame while earlier ones are in flight.
    /// The encoder compares against the last frame it actually produced, so skipped frames cost nothing.
    ///
    /// Samples quantized for a mode that has since been switched away from are
    /// dropped (the encoder would reject their size), and so are samples older
    /// than ones already submitted (a redraw racing a newer frame).
    private func submit(samples: [UInt8], raw: [UInt8]?, width: Int, height: Int, region: CanvasRect, mode: Mode, seq: Int,
                        captured: TimeInterval, fresh: Bool) {
        guard !ended, capture != nil else { return }
        // Paused: the change only lights B's activity lamp; the frame waits in `paced` for resume.
        if fresh, let m = outbox.changed(now: uptimeSeconds()) { transmit(m) }
        guard mode == sampleLock.withLock({ sampleMode }), seq >= newestSubmittedSeq else { return }
        newestSubmittedSeq = seq
        lastWidth = width
        lastHeight = height
        paced?.offer(samples: samples, raw: raw, width: width, height: height, region: region, captured: captured)
    }

    private func makePacedSender(mode: Mode, fps: Int) {
        let paced = PacedSender(mode: mode, fps: fps, now: uptimeSeconds) {
            [weak self] region, payload in
            guard let self, !self.ended else { return }
            let bytes = Message.frame(region: region, payload).encoded()
            self.bytesThisSecond += bytes.count
            self.framesThisSecond += 1
            self.connection.send(content: Data(bytes), completion: .contentProcessed { [weak self] error in
                guard let self, !self.ended else { return }
                if let error { self.end("send failed: \(error.localizedDescription)") }
            })
        }
        paced.onLevelChange = { [weak self] level in self?.levelChanged(level) }
        paced.onEncoded = { [weak self] in self?.focusSession?.encoded($0) }
        self.paced = paced
    }

    /// What B asked for: the stream at saving level 0.
    private var ceiling: StreamSpec { StreamSpec(mode: requestedMode, fps: requestedFps, density: requestedDensity) }

    private func applyLevel(_ level: Int) {
        let s = SaveLadder.stream(level: level, ceiling: ceiling)
        setStream(s.mode, fps: s.fps, density: s.density)
    }

    /// Creates or drops the focus session to match B's focus bit (F5: nothing exists while it is off).
    private func syncFocus() {
        guard !ended else { return }
        if requestedFocus, !desktop, let app, focusSession == nil {
            let session = FocusSession(pid: app.processIdentifier, display: display, queue: queue,
                                       send: { [weak self] in self?.send($0) }, log: { [output] in output.log($0) })
            focusSession = session
            session.windows(table)
            session.locked(sentLocked ?? false)
            session.start()
        } else if !requestedFocus, let session = focusSession {
            session.stop()
            focusSession = nil
        }
    }

    private func levelChanged(_ level: Int) {
        guard !ended else { return }
        output.log(level == 0 ? "network recovered: back to the requested stream" : "slow network: saving level \(level)")
        applyLevel(level)
        send(.saving(UInt8(level)))
    }

    private func tick() {
        guard !ended, capture != nil else { return }
        paced?.tick()
        if let m = outbox.due(now: uptimeSeconds()) { transmit(m) }
        let kbps = Double(bytesThisSecond) * 8 / 1000
        let p = paced?.takeStats()
        if output.json {
            output.emit(.stats(kbps: kbps, fps: framesThisSecond, width: lastWidth, height: lastHeight,
                               rttMs: p?.rttMs, baseRttMs: p?.baseRttMs, latencyMs: p?.latencyMs, weak: p?.weak ?? false,
                               fulls: p?.fullFrames ?? 0, encMs: p?.encodeMsMax))
        } else {
            func n(_ v: Int?) -> String { v.map(String.init) ?? "-" }
            output.log(String(format: "[stats] %.1f kbps %d fps %dx%d rtt %@ base %@ latency %@ inflight %d/%d fulls %d encMs %@%@",
                              kbps, framesThisSecond, lastWidth, lastHeight, n(p?.rttMs), n(p?.baseRttMs), n(p?.latencyMs),
                              p?.inFlight ?? 0, p?.cap ?? 0, p?.fullFrames ?? 0, n(p?.encodeMsMax), p?.weak == true ? " weak" : ""))
        }
        bytesThisSecond = 0
        framesThisSecond = 0
        // Closing every window does not end the session; quitting the app does (spec §2.5).
        if let app, app.isTerminated {
            fail("\(windowTitle("", appName: app.localizedName)) quit")
        }
        // Backstop for a missed change notification (the only check for a desktop session's focus).
        sendInputSource()
        sendLocked()
        secureWatcher?.check()
    }

    // MARK: Input source (v8)

    /// Tells the client A's input source now and on every change.
    private func startInputSource() {
        let watcher = InputSourceWatcher(queue: queue) { [weak self] in self?.sendInputSource() }
        watcher.start()
        inputWatcher = watcher
        sendInputSource()
    }

    /// Sends A's input source if it differs from the last one sent, or always with `force`.
    /// Read here on the session queue, so a change seen now never overtakes an earlier select.
    private func sendInputSource(force: Bool = false) {
        guard !ended, !failing, inputWatcher != nil, let now = InputSources.current(),
              force || now != sentInputSource else { return }
        sentInputSource = now
        send(now.message)
    }

    /// Selects `id`, waits up to 300 ms for TIS to report it, then reports what A has (also when
    /// `id` is unknown). Synchronous: the text or key B sent next lands in the new source.
    private func selectInput(_ id: String) {
        if let (target, switched) = InputSources.select(id) {
            if switched {
                let deadline = ProcessInfo.processInfo.systemUptime + 0.3
                while InputSources.current()?.id != target, ProcessInfo.processInfo.systemUptime < deadline {
                    usleep(10_000)
                }
                // The app hears of the switch on its own path; give it a moment before B's next input.
                usleep(50_000)
            }
        } else {
            output.log("could not select input source \(id.isEmpty ? "(ASCII layout)" : fitted(id, limit: 200))")
        }
        sendInputSource(force: true)
    }

    // MARK: Mode, frame rate and density switching

    private func streamDescription(_ mode: Mode) -> String {
        "\(mode.name), \(fps) fps, density \(String(format: "%.2f", density))"
    }

    private func setStream(_ newMode: Mode, fps newFps: Int, density newDensity: Float) {
        let oldMode = sampleLock.withLock { sampleMode }
        guard newMode != oldMode || newFps != fps || newDensity != density else { return }
        if newFps != fps || newDensity != density {
            fps = newFps
            density = newDensity
            paced?.setFps(newFps)
            if let capture {
                // No encoder reset: the encoder sends a full frame itself when the
                // density (pixels per point) changes by more than 1 %.
                updateCapture(capture)
            }
        }
        output.log("stream -> \(streamDescription(newMode))")
        guard newMode != oldMode else { return }
        // A new encoder starts with a full frame, which also restarts both
        // ends' compression streams. Old-mode samples still queued are dropped.
        let redraw: (CVPixelBuffer, CanvasRect, Int)? = sampleLock.withLock {
            sampleMode = newMode
            return latest.map { ($0.buffer, $0.region, latestSeq) }
        }
        paced?.setMode(newMode)
        if let (pixelBuffer, region, seq) = redraw {
            let captured = uptimeSeconds()
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                self?.quantizeAndSubmit(pixelBuffer, region: region, mode: newMode, seq: seq, captured: captured)
            }
        }
    }

    // MARK: Remote resize

    /// Content size + title row, kept on the display and at least 100 x 100 (spec §3.4).
    private func resize(_ window: WindowInfo, content: CGSize) {
        guard let app else { return }
        let frame = window.globalFrame(display: display)
        let size = windowSize(forContent: content, titleRow: CGFloat(window.titleBar), origin: frame.origin, screen: display)
        if !WindowResizer.resize(pid: app.processIdentifier, frame: frame, to: size) {
            output.log("could not resize a window (the app may not allow it)")
        }
    }

    // MARK: Sending and ending

    /// Capture runs at 1 fps while paused: enough to see that the picture changed.
    private var captureRate: Int { outbox.paused ? 1 : fps }

    /// Pauses or resumes the pictures (v15 `setStream` fps 0). Resuming sends what was held first,
    /// then the held frame as a diff against the last one B got.
    private func setPaused(_ on: Bool) {
        guard on != outbox.paused else { return }
        let held = outbox.setPaused(on, now: uptimeSeconds())
        output.log(on ? "paused: B is not showing this session" : "resumed")
        for m in held { transmit(m) }
        if let capture { updateCapture(capture) }
        paced?.setPaused(on)
    }

    private var captureUpdate: Task<Void, Never>?

    /// Capture follows `captureRate` and `density`, in the order asked: one `set_stream` can both
    /// change the density and pause or resume, and separate Tasks would run in either order.
    private func updateCapture(_ capture: WindowCapture) {
        let (fps, density, before) = (captureRate, Double(self.density), captureUpdate)
        captureUpdate = Task {
            await before?.value
            await capture.setStream(fps: fps, density: density)
        }
    }

    /// Sends `message` unless a pause holds it back (`PauseOutbox`).
    private func send(_ message: Message) {
        guard let m = outbox.pass(message, now: uptimeSeconds()) else { return }
        transmit(m)
    }

    private func transmit(_ message: Message) {
        connection.send(content: Data(message.encoded()), completion: .contentProcessed { [weak self] error in
            if let error { self?.end("send failed: \(error.localizedDescription)") }
        })
    }

    /// Tells the client why, then ends the session.
    func fail(_ reason: String) {
        failing = true
        guard !ended else { return }
        connection.send(content: Data(Message.error(reason).encoded()),
                        completion: .contentProcessed { [weak self] _ in self?.end(reason) })
        queue.asyncAfter(deadline: .now() + 1) { [weak self] in self?.end(reason) }
    }

    /// Reads the menu bar `delay` seconds from now, replacing a read not yet
    /// started, and sends it if it differs from the last one sent.
    private func scheduleMenuRead(after delay: Double) {
        guard let app else { return }
        pendingMenuRead?.cancel()
        let pid = app.processIdentifier
        let read = DispatchWorkItem { [weak self] in
            let items = MenuBarReader.read(pid: pid)
            self?.queue.async {
                guard let self, !self.ended, items != self.menuBar else { return }
                self.menuBar = items
                self.send(.menuBar(items))
            }
        }
        pendingMenuRead = read
        menuQueue.asyncAfter(deadline: .now() + delay, execute: read)
    }

    /// Another client's valid hello replaced this one: tell B who, then end as usual (R3, R5).
    func takeOver(by name: String?) {
        let reason = takenOverError(by: name)
        end(reason, farewell: .error(reason))
    }

    /// With `farewell`, the connection closes once it is sent, or after 1 s.
    func end(_ reason: String, farewell: Message? = nil) {
        guard !ended else { return }
        ended = true
        inputTimer?.cancel()
        inputTimer = nil
        pendingMenuRead?.cancel()
        pendingMenuRead = nil
        timer?.cancel()
        timer = nil
        settleTimer?.cancel()
        settleTimer = nil
        pollTimer?.cancel()
        pollTimer = nil
        lockWaitTimer?.cancel()
        lockWaitTimer = nil
        console?.stop()
        console = nil
        paster?.end()
        paster = nil
        menuHold.end()
        deferred = nil
        focusSession?.stop()
        focusSession = nil
        sampleLock.withLock { appState.take() }?.stop()
        pendingRules = nil
        clipWatcher?.stop()
        clipWatcher = nil
        inputWatcher?.stop()
        inputWatcher = nil
        secureWatcher?.stop()
        secureWatcher = nil
        if let activationObserver { NSWorkspace.shared.notificationCenter.removeObserver(activationObserver) }
        activationObserver = nil
        transfers = nil
        capture?.stop()
        capture = nil
        injector?.releaseAll()
        injector = nil
        awake.end()
        paced = nil
        if let farewell {
            let connection = self.connection
            connection.send(content: Data(farewell.encoded()), completion: .contentProcessed { _ in connection.cancel() })
            queue.asyncAfter(deadline: .now() + 1) { connection.cancel() }
        } else {
            connection.cancel()
        }
        onEnd(self, reason, started)
    }
}

/// CLOCK_UPTIME_RAW in seconds: the clock PacedSender's `now` and `captured` share.
func uptimeSeconds() -> TimeInterval {
    Double(clock_gettime_nsec_np(CLOCK_UPTIME_RAW)) / 1e9
}
