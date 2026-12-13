import CoreGraphics
import Foundation
import RappCore

/// The `rapp/session` method channel between the GUI's Dart side and its macOS runner, as pure
/// functions: method calls become `ChannelCommand`s, `SessionEvent`s become method calls back.
/// Arguments are maps; `sid` is the hub's session id.

public enum ChannelError: Error, Equatable {
    /// A method this build does not handle (the runner answers "not implemented").
    case unknown(String)
    /// A field is missing, has the wrong type or is out of range.
    case bad(String)
}

public enum ChannelCommand: Equatable {
    case initialize
    case start(sid: Int64, port: UInt16, token: String, mode: Mode, fps: UInt8, density: DensityChoice)
    case close(sid: Int64)
    case mouse(sid: Int64, Message)
    case scroll(sid: Int64, Message)
    /// A press and a release, for the composer's key row.
    case key(sid: Int64, keyCode: UInt16, modifiers: UInt64)
    /// One press or one release of a key (⌘Tab needs the held ⌘ across keys).
    case keyEvent(sid: Int64, keyCode: UInt16, modifiers: UInt64, down: Bool)
    /// An external keyboard's next key carries these modifiers too (the iOS runner uses it; macOS ignores it).
    case latch(sid: Int64, modifiers: UInt64)
    case resize(sid: Int64, Message)
    case selectWindow(sid: Int64, window: UInt32)
    /// The part of A's window `window` that B shows now (`rect`, A points) at `zoom`; window 0 lifts the limit.
    case setView(sid: Int64, window: UInt32, rect: CanvasRect, zoom: Float)
    /// Press the close button of A's window `window` (the session stays up).
    case closeWindow(sid: Int64, window: UInt32)
    /// Select A's input source `id`; "" selects A's ASCII-capable layout (v8 hosts).
    case selectInput(sid: Int64, id: String)
    case setStream(sid: Int64, mode: Mode, fps: UInt8, density: DensityChoice, pinned: Bool, focus: Bool = false)
    /// Stop one transfer (`id`) or, without an id, all of them.
    case cancelTransfer(sid: Int64, id: UInt32?)
    /// Take a copy of A's clip `clip` onto B (answered with a `clipCopyReply`).
    case fetchClip(sid: Int64, clip: UInt32)
    /// Put B's copy `copy` on B's clipboard.
    case copyLocal(copy: Int)
    /// Forget B's copy `copy`.
    case dropCopy(copy: Int)
    /// Write B's copy `copy` into the data dir (answered with `{"path"}` or `{"error"}`).
    case pinSave(copy: Int, textDir: String, fileDir: String, stem: String)
    /// Read a saved copy back as a new copy (answered with `{"copy", "kind"}` or null).
    case pinLoad(path: String)
    /// Show the file at `path` in Finder.
    case reveal(path: String)
    /// The session whose picture has keyboard focus; nil for none. `compose`: a letter key on it
    /// opens the writing panel (type-to-compose) instead of going to A. `voice`: holding the voice
    /// hotkey on it starts voice input (macOS). `bar`: a printable key typed with a Chinese (not ASCII) local input
    /// source opens the inline bar (inline-ime §4.3).
    case pictureFocus(sid: Int64?, compose: Bool, voice: Bool, bar: Bool = false)
    /// The text terminal whose stage has the keys and whose inline bar may open; nil for none (macOS).
    case termFocus(sid: Int64?)
    /// The session whose inline bar has the caret; nil for none. `voice`: holding the voice hotkey there starts voice
    /// input, as on the picture (macOS).
    case barFocus(sid: Int64?, voice: Bool)
    /// The clipboard (SF-261212-04): `sid` is the session in use (its picture on the stage), `carrier` the session
    /// of the same machine that has its clipboard (usually `sid`); nil for none. `keys`: how that machine reads the
    /// keys; `clipSet`: its host takes `clipSet`; `clipMenu`: its host takes `clipHold` (the right-click menu's paste,
    /// SF-261212-06). Whether rApp itself is in front is the runner's to know.
    case clipboardActive(sid: Int64?, carrier: Int64?, keys: ClipKeys, clipSet: Bool, clipMenu: Bool = false)
    /// Which key starts voice input on the stage picture (gui.json's value; macOS).
    case setVoiceHotkey(VoiceHotkey)
    /// The writing panel's shortcut, which the picture keeps from A (gui.json's value; macOS).
    case setComposerHotkey(ComposerHotkey)
    /// Dart's voice input for `sid` ended on its own: the gate swallows until the hotkey is up (macOS).
    case voiceEnd(Int64)
    /// Re-dispatch the key events held for `sid`'s compose letter into rApp's own window.
    case composeReplay(sid: Int64)
    /// Pause (`on` false) or resume switching A to English before a key.
    case autoEnglish(sid: Int64, on: Bool)
    /// Take A's clipboard entry `clip` onto B's clipboard, or (insert) into the composer.
    case clipPick(sid: Int64, clip: UInt32, insert: Bool)
    /// Press the A menu item at `path` (indices into the last menu, separators counted).
    case menuPick(sid: Int64, path: [UInt16])
    /// Move A's window to the top-left stack slot and raise it.
    case moveTopLeft(sid: Int64, window: UInt32)
    /// ⌘V in the composer: read B's clipboard; answered with a `pasteResultPayload`.
    case composerPaste(sid: Int64)
    /// 「附件」: pick files; answered with a `pasteResultPayload`.
    case composerAttach(sid: Int64)
    /// Send the editor's pieces (`{"text": s}` or `{"block": n}`, in order).
    case composerSend(sid: Int64, pieces: [ComposerPiece])
    /// A chip was removed from the editor.
    case composerDropBlock(sid: Int64, block: Int)
    /// Move the session from the stage into native windows (answered by a `detached` call).
    case detach(sid: Int64)
    /// Put a detached session back on the stage (answered by a `detached` call).
    case attach(sid: Int64)
    /// Bring a detached session's windows to the front, the last key one as key.
    case raiseDetached(sid: Int64)
    /// Hide a detached session's windows (outside the GUI's scope) or show them again where they were; no focus taken.
    case setDetachedHidden(sid: Int64, hidden: Bool)
    /// The windows the GUI hides for this session (its app profile's rules); detached windows leave them out.
    case setHidden(sid: Int64, windows: [UInt32])
    /// Type `password` at A's lock screen (v10).
    case unlock(sid: Int64, password: String)
    /// A strip of text over the top of every detached window of the session; "" takes it away.
    case setBanner(sid: Int64, text: String)
    /// Ask A to close the cover `id` of a dismissable `covered` (v13).
    case dismissCover(sid: Int64, id: UInt32)
    /// The system is short of memory (iOS): a disconnected session off the stage lets go of its window textures.
    case dropTextures(sid: Int64)
    /// This session's app-state rules pack (v16), UTF-8 JSON; "" = no rules.
    case stateRules(sid: Int64, json: String)
    /// The app locked (app lock) or opened again: locked, A gets the releases of what it holds, then no key and no
    /// voice hotkey goes to any session.
    case setLocked(Bool)
}

/// Longest input source id `select_input` passes on (hosts cut theirs to 1024 bytes).
public let maxInputSourceID = 1024

/// Parses one Dart call. Missing fields, wrong types and out-of-range values throw
/// `ChannelError.bad(method)`; sizes and click counts clamp to what the protocol carries.
public func channelCommand(_ method: String, _ args: Any?) throws -> ChannelCommand {
    if method == "init" { return .initialize }
    let known: Set<String> = ["start", "close", "mouse", "scroll", "key", "key_event", "latch", "resize", "select_window", "set_view", "set_stream",
                              "cancel_transfer", "picture_focus", "compose_replay", "clip_pick", "menu_pick", "move_top_left",
                              "composer_paste", "composer_attach", "composer_send", "composer_drop_block",
                              "detach", "attach", "raise_detached", "set_detached_hidden", "fetch_clip", "copy_local", "drop_copy", "reveal",
                              "pin_save", "pin_load", "set_hidden", "close_window", "select_input", "auto_english",
                              "unlock", "set_banner", "dismiss_cover", "drop_textures", "state_rules", "set_voice_hotkey", "set_composer_hotkey", "voice_end",
                              "clipboard_active", "term_focus", "bar_focus", "set_locked"]
    guard known.contains(method) else { throw ChannelError.unknown(method) }
    guard let map = args as? [String: Any] else { throw ChannelError.bad(method) }
    let a = Args(method: method, map: map)
    if method == "picture_focus" {
        // `sid` is required but may be null (Dart's null arrives as NSNull).
        guard let raw = map["sid"] else { throw ChannelError.bad(method) }
        let compose = map["compose"] is NSNull ? false : try a.optionalBool("compose")
        let voice = map["voice"] is NSNull ? false : try a.optionalBool("voice")
        let bar = map["bar"] is NSNull ? false : try a.optionalBool("bar")
        return .pictureFocus(sid: raw is NSNull ? nil : try a.int("sid"), compose: compose, voice: voice, bar: bar)
    }
    if method == "term_focus" || method == "bar_focus" {
        // `sid` is required but may be null.
        guard let raw = map["sid"] else { throw ChannelError.bad(method) }
        let sid = raw is NSNull ? nil : try a.int("sid")
        if method == "term_focus" { return .termFocus(sid: sid) }
        let voice = map["voice"] is NSNull ? false : try a.optionalBool("voice")
        return .barFocus(sid: sid, voice: voice)
    }
    if method == "clipboard_active" {
        // `sid` and `carrier` are required but may be null; `keys`, `clip_set` and `clip_menu` default to a Mac without them.
        guard let rawSid = map["sid"], let rawCarrier = map["carrier"] else { throw ChannelError.bad(method) }
        let sid = rawSid is NSNull ? nil : try a.int("sid")
        let carrier = rawCarrier is NSNull ? nil : try a.int("carrier")
        var keys = ClipKeys.mac
        if let raw = map["keys"], !(raw is NSNull) {
            guard let name = raw as? String, let k = ClipKeys(rawValue: name) else { throw ChannelError.bad(method) }
            keys = k
        }
        let clipSet = map["clip_set"] is NSNull ? false : try a.optionalBool("clip_set")
        let clipMenu = map["clip_menu"] is NSNull ? false : try a.optionalBool("clip_menu")
        return .clipboardActive(sid: sid, carrier: carrier ?? sid, keys: keys, clipSet: clipSet, clipMenu: clipMenu)
    }
    switch method {
    case "set_voice_hotkey": return .setVoiceHotkey(VoiceHotkey(json: map["hotkey"]))
    case "set_locked": return .setLocked(try a.bool("locked"))
    case "set_composer_hotkey": return .setComposerHotkey(ComposerHotkey(json: map["hotkey"]))
    case "copy_local": return .copyLocal(copy: try a.block("copy"))
    case "drop_copy": return .dropCopy(copy: try a.block("copy"))
    case "pin_save":
        return .pinSave(copy: try a.block("copy"), textDir: try a.string("text_dir"), fileDir: try a.string("file_dir"),
                        stem: try a.string("stem"))
    case "pin_load": return .pinLoad(path: try a.string("path"))
    case "reveal": return .reveal(path: try a.string("path"))
    default: break
    }
    let sid = try a.int("sid")
    switch method {
    case "fetch_clip":
        guard let clip = UInt32(exactly: try a.int("clip")) else { throw ChannelError.bad(method) }
        return .fetchClip(sid: sid, clip: clip)
    case "start":
        guard let port = UInt16(exactly: try a.int("port")), port != 0 else { throw ChannelError.bad(method) }
        return .start(sid: sid, port: port, token: try a.string("token"), mode: try a.mode(), fps: try a.fps(),
                      density: try a.density())
    case "close":
        return .close(sid: sid)
    case "compose_replay":
        return .composeReplay(sid: sid)
    case "mouse":
        let kinds: [String: MouseKind] = ["down": .down, "up": .up, "drag": .drag, "move": .move]
        let buttons: [String: MouseButton] = ["left": .left, "right": .right]
        guard let kind = kinds[try a.string("kind")], let button = buttons[try a.string("button")] else {
            throw ChannelError.bad(method)
        }
        return .mouse(sid: sid, .mouse(kind: kind, button: button, window: try a.window(), x: try a.float("x"),
                                       y: try a.float("y"), clickCount: UInt8(clamping: try a.int("clicks"))))
    case "scroll":
        return .scroll(sid: sid, .scroll(window: try a.window(), x: try a.float("x"), y: try a.float("y"),
                                         dx: try a.float("dx"), dy: try a.float("dy")))
    case "key":
        guard let code = UInt16(exactly: try a.int("keyCode")), let modifiers = UInt64(exactly: try a.int("modifiers")) else {
            throw ChannelError.bad(method)
        }
        return .key(sid: sid, keyCode: code, modifiers: modifiers)
    case "key_event":
        guard let code = UInt16(exactly: try a.int("keyCode")), let modifiers = UInt64(exactly: try a.int("modifiers")) else {
            throw ChannelError.bad(method)
        }
        return .keyEvent(sid: sid, keyCode: code, modifiers: modifiers, down: try a.bool("down"))
    case "latch":
        guard let modifiers = UInt64(exactly: try a.int("modifiers")) else { throw ChannelError.bad(method) }
        return .latch(sid: sid, modifiers: modifiers)
    case "resize":
        return .resize(sid: sid, .resize(window: try a.window(), width: try a.size("w"), height: try a.size("h")))
    case "select_window":
        return .selectWindow(sid: sid, window: try a.window())
    case "set_view":
        return .setView(sid: sid, window: try a.window(),
                        rect: CanvasRect(x: try a.float("x"), y: try a.float("y"), w: try a.float("w"), h: try a.float("h")),
                        zoom: try a.float("zoom"))
    case "close_window":
        return .closeWindow(sid: sid, window: try a.window())
    case "auto_english":
        return .autoEnglish(sid: sid, on: try a.bool("on"))
    case "select_input":
        let id = try a.string("id")
        guard id.utf8.count <= maxInputSourceID else { throw ChannelError.bad(method) }
        return .selectInput(sid: sid, id: id)
    case "unlock":
        let password = try a.string("password")
        guard password.utf8.count <= unlockPasswordLimit else { throw ChannelError.bad(method) }
        return .unlock(sid: sid, password: password)
    case "set_banner":
        return .setBanner(sid: sid, text: try a.string("text"))
    case "dismiss_cover":
        guard let id = UInt32(exactly: try a.int("id")) else { throw ChannelError.bad(method) }
        return .dismissCover(sid: sid, id: id)
    case "state_rules":
        let json = try a.string("json")
        guard json.utf8.count <= stateRulesLimit else { throw ChannelError.bad(method) }
        return .stateRules(sid: sid, json: json)
    case "drop_textures":
        return .dropTextures(sid: sid)
    case "voice_end":
        return .voiceEnd(sid)
    case "set_stream":
        return .setStream(sid: sid, mode: try a.mode(), fps: try a.fps(pause: true), density: try a.density(),
                          pinned: try a.optionalBool("pinned"), focus: try a.optionalBool("focus"))
    case "clip_pick":
        guard let clip = UInt32(exactly: try a.int("clip")) else { throw ChannelError.bad(method) }
        return .clipPick(sid: sid, clip: clip, insert: try a.bool("insert"))
    case "menu_pick":
        return .menuPick(sid: sid, path: try a.path())
    case "move_top_left":
        return .moveTopLeft(sid: sid, window: try a.window())
    case "composer_paste":
        return .composerPaste(sid: sid)
    case "composer_attach":
        return .composerAttach(sid: sid)
    case "composer_send":
        return .composerSend(sid: sid, pieces: try a.pieces())
    case "composer_drop_block":
        return .composerDropBlock(sid: sid, block: try a.block("block"))
    case "detach":
        return .detach(sid: sid)
    case "attach":
        return .attach(sid: sid)
    case "raise_detached":
        return .raiseDetached(sid: sid)
    case "set_detached_hidden":
        return .setDetachedHidden(sid: sid, hidden: try a.bool("hidden"))
    case "set_hidden":
        return .setHidden(sid: sid, windows: try a.windows())
    default:
        var id: UInt32?
        if let raw = map["id"], !(raw is NSNull) {
            guard let i = UInt32(exactly: try a.int("id")) else { throw ChannelError.bad(method) }
            id = i
        }
        return .cancelTransfer(sid: sid, id: id)
    }
}

/// Reads typed fields out of one call's argument map.
private struct Args {
    let method: String
    let map: [String: Any]

    private var bad: ChannelError { .bad(method) }

    /// A number that is not a boolean (booleans bridge to NSNumber too).
    private func number(_ key: String) throws -> NSNumber {
        guard let n = map[key] as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() else { throw bad }
        return n
    }

    func int(_ key: String) throws -> Int64 {
        let n = try number(key)
        guard CFNumberIsFloatType(n) else { return n.int64Value }
        let d = n.doubleValue
        guard d.isFinite, d.rounded() == d, let i = Int64(exactly: d) else { throw bad }
        return i
    }

    func float(_ key: String) throws -> Float {
        let f = Float(try number(key).doubleValue)
        guard f.isFinite else { throw bad }
        return f
    }

    func string(_ key: String) throws -> String {
        guard let s = map[key] as? String else { throw bad }
        return s
    }

    func bool(_ key: String) throws -> Bool {
        guard let n = map[key] as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() else { throw bad }
        return n.boolValue
    }

    /// A boolean that may be absent (false); present but not a boolean is an error.
    func optionalBool(_ key: String) throws -> Bool {
        map[key] == nil ? false : try bool(key)
    }

    /// A non-empty list of u16 menu indices.
    func path() throws -> [UInt16] {
        guard let raw = map["path"] as? [Any], (1...maxMenuDepth).contains(raw.count) else { throw bad }
        return try raw.map { item in
            guard let n = item as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(), !CFNumberIsFloatType(n),
                  let i = UInt16(exactly: n.int64Value) else { throw bad }
            return i
        }
    }

    /// A list of window ids: non-negative integers that fit a u32 (may be empty).
    func windows() throws -> [UInt32] {
        guard let raw = map["windows"] as? [Any] else { throw bad }
        return try raw.map { item in
            guard let n = item as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(), !CFNumberIsFloatType(n),
                  let i = UInt32(exactly: n.int64Value) else { throw bad }
            return i
        }
    }

    /// A block number: a positive integer.
    func block(_ key: String) throws -> Int {
        guard let n = Int(exactly: try int(key)), n > 0 else { throw bad }
        return n
    }

    /// The composer's pieces: each a map with exactly one of `text` (a string) or `block` (a block number).
    func pieces() throws -> [ComposerPiece] {
        guard let raw = map["pieces"] as? [Any] else { throw bad }
        return try raw.map { item in
            guard let m = item as? [String: Any], m.count == 1 else { throw bad }
            if let text = m["text"] {
                guard let text = text as? String else { throw bad }
                return .text(text)
            }
            return .chunk(try Args(method: method, map: m).block("block"))
        }
    }

    func window() throws -> UInt32 {
        guard let id = UInt32(exactly: try int("window")) else { throw bad }
        return id
    }

    /// A content size in points, rounded and clamped to the protocol's u16.
    func size(_ key: String) throws -> UInt16 {
        let r = try float(key).rounded()
        return r <= 0 ? 0 : r >= Float(UInt16.max) ? .max : UInt16(r)
    }

    func mode() throws -> Mode {
        guard let m = Mode(name: try string("mode")) else { throw bad }
        return m
    }

    /// `start` needs a picture rate; only `set_stream` may pause (0).
    func fps(pause: Bool = false) throws -> UInt8 {
        guard let f = UInt8(exactly: try int("fps")), (pause ? allowedStreamFps : allowedFps).contains(f) else { throw bad }
        return f
    }

    func density() throws -> DensityChoice {
        switch try string("density") {
        case "saver1x": return .saver1x
        case "adaptive": return .adaptive
        case "original": return .original
        default: throw bad
        }
    }
}

/// The channel's name for each window kind (same names as Dart's `WindowKind`).
public func channelName(_ kind: WindowKind) -> String {
    switch kind {
    case .normal: return "normal"
    case .dialog: return "dialog"
    case .floating: return "floating"
    case .sheet: return "sheet"
    case .popover: return "popover"
    case .menu: return "menu"
    case .tooltip: return "tooltip"
    }
}

/// The Dart call for `e`, or nil for events with none (`.surfaces` only wakes textures).
/// `textures` maps window ids to their Flutter texture ids; a window without one sends null.
/// `bases` does the same for the full-window base pictures (iOS only); a window without one sends no `base`.
public func eventPayload(_ e: SessionEvent, sid: Int64, textures: [UInt32: Int64], bases: [UInt32: Int64] = [:]) -> (method: String, args: [String: Any])? {
    func payload(_ method: String, _ fields: [String: Any]) -> (method: String, args: [String: Any]) {
        (method, fields.merging(["sid": sid]) { $1 })
    }
    switch e {
    case let .ready(appName):
        return payload("ready", ["appName": appName])
    case let .windows(windows):
        return payload("windows", ["windows": windows.map { w -> [String: Any] in
            let i = w.info
            var fields: [String: Any] = [
                "id": Int(i.id), "parent": Int(i.parent), "kind": channelName(i.kind), "title": i.title,
                "x": Double(i.rect.x), "y": Double(i.rect.y), "w": Double(i.rect.w), "h": Double(i.rect.h),
                "titleBar": Double(i.titleBar), "resizable": i.resizable, "focused": i.focused,
                "texture": textures[i.id].map { $0 as Any } ?? NSNull(),
                "visible": [w.visible.minX, w.visible.minY, w.visible.width, w.visible.height].map { Double($0) },
            ]
            if let base = bases[i.id] { fields["base"] = base }
            return fields
        }])
    case .surfaces:
        return nil
    case let .traffic(bytes, frames):
        return payload("traffic", ["bytes": bytes, "frames": frames])
    case let .clips(rows):
        return payload("clipboard", ["clips": rows.map { ["id": Int($0.id), "title": $0.title, "pickable": $0.pickable, "kind": $0.kind] }])
    case let .menu(items):
        func encode(_ items: [MenuItem]) -> [[String: Any]] {
            items.map {
                ["title": $0.title, "enabled": $0.enabled, "checked": $0.checked, "separator": $0.separator,
                 "shortcut": shortcutText(key: $0.key, modifiers: $0.modifiers), "children": encode($0.children)]
            }
        }
        return payload("menu", ["items": encode(items)])
    case let .transferStatus(status):
        return payload("transfer_status", ["status": status.map { $0 as Any } ?? NSNull()])
    case let .transferProgress(p):
        var fields: [String: Any] = ["id": Int(p.id), "dir": p.dir.rawValue, "name": p.name, "done": Int(p.done),
                                     "total": Int(p.total), "state": p.state.rawValue]
        if let kind = p.kind { fields["kind"] = "\(kind)" }
        if let path = p.path { fields["path"] = path }
        if let error = p.error { fields["error"] = error }
        return payload("transfer", fields)
    case let .composer(.sending(sending)):
        return payload("composer", ["sending": sending])
    case let .composer(.done(sent, failure)):
        return payload("composer", ["done": ["sent": sent, "failure": failure.map { $0 as Any } ?? NSNull()]])
    case .composer(.insert(.nothing)):
        return nil
    case let .composer(.insert(result)):
        return payload("composer_insert", pasteResultPayload(result))
    case let .inputBlocked(by):
        return payload("input_blocked", ["by": by])
    case let .saving(level):
        return payload("weak", ["on": level > 0, "level": level])
    case let .rtt(ms):
        return payload("rtt", ["ms": ms])
    case let .stalled(on):
        return payload("stalled", ["on": on])
    case let .inputSource(id, name, ascii):
        return payload("input_source", ["id": id, "name": name, "ascii": ascii])
    case let .screenLocked(locked):
        return payload("screen_locked", ["locked": locked])
    case let .focusRegion(window, rects):
        return payload("focus", ["window": window, "rects": rects.map { [Double($0.x), Double($0.y), Double($0.w), Double($0.h)] }])
    case let .covered(id, name, bundleID, dismissable):
        return payload("covered", ["id": id, "name": name, "bundle": bundleID, "dismissable": dismissable])
    case let .appOpened(bundleID, name):
        return payload("app_opened", ["bundle": bundleID, "name": name])
    case let .secureFocus(on):
        return payload("secure_focus", ["on": on])
    case let .appState(json):
        return payload("app_state", ["json": json])
    case let .disconnected(reason):
        return payload("disconnected", ["reason": reason])
    case let .closed(reason):
        return payload("closed", ["reason": reason])
    }
}

private func chipPayload(_ chip: BlockChip) -> [String: Any] {
    var d: [String: Any] = ["n": chip.n, "label": chip.label, "kind": chip.kind, "bytes": chip.bytes]
    if let text = chip.text { d["text"] = text }
    if let name = chip.name { d["name"] = name }
    return d
}

/// A paste, attach or insert result as Dart's `PasteResult` reads it: `text`, `blocks`
/// (`[{n, label, kind, bytes, text?, name?}]`) or `status`; empty for nothing.
public func pasteResultPayload(_ r: PasteResult) -> [String: Any] {
    switch r {
    case let .text(text): return ["text": text]
    case let .blocks(chips): return ["blocks": chips.map(chipPayload)]
    case let .status(status): return ["status": status]
    case .nothing: return [:]
    }
}

/// Which window textures to register and unregister when a window table arrives: by id only, so
/// a table re-sent with the same ids (the captured part changed) changes nothing.
public func textureChanges(have: Set<UInt32>, windows: [SessionWindow]) -> (register: [UInt32], unregister: [UInt32]) {
    var seen = Set<UInt32>()
    var register = [UInt32]()
    for w in windows where seen.insert(w.info.id).inserted && !have.contains(w.info.id) {
        register.append(w.info.id)
    }
    return (register, have.subtracting(seen).sorted())
}

/// What the runner answers Dart's `fetch_clip` with: the new copy's number, or the reason it failed.
public func clipCopyReply(_ r: Result<Int, TransferFailure>) -> [String: Any] {
    switch r {
    case let .success(n): return ["copy": n]
    case let .failure(f): return ["error": f.reason]
    }
}
