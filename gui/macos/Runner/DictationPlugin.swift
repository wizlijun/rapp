import Cocoa
import CoreAudio
import FlutterMacOS
import RappSession

/// 豆包说完直接发到远端 (dictation-clip design 2026-12-07): while rapp's window has the keys, watches 豆包输入法's use of
/// the microphone and the clipboard, and hands Dart the text a recording left there. DictationClip decides which change
/// that is. Nothing is polled while 豆包 has no audio process, and the clipboard is read only for a text it is owed.
///
/// Channel `rapp/dictation`. Dart calls `enable` (bool); native sends `start` {id}, `stop`, `text` {id, text},
/// `drop` {id, why}, `paste_access` {denied} and `log` {line} (never words).
final class DictationPlugin {
  private static var shared: DictationPlugin?

  private weak var window: NSWindow?
  private let channel: FlutterMethodChannel
  private var observers: [NSObjectProtocol] = []
  private var enabled = false
  private var front = false
  private var timer: Timer?
  private var clip = DictationClip()
  /// 豆包's audio processes, by CoreAudio object.
  private var apps: [AudioObjectID: String] = [:]
  private var listener: AudioObjectPropertyListenerBlock?

  static func register(with registrar: FlutterPluginRegistrar, window: NSWindow) {
    shared = DictationPlugin(messenger: registrar.messenger, window: window)
  }

  private init(messenger: FlutterBinaryMessenger, window: NSWindow) {
    self.window = window
    channel = FlutterMethodChannel(name: "rapp/dictation", binaryMessenger: messenger)
    channel.setMethodCallHandler { [weak self] call, result in
      guard call.method == "enable", let on = call.arguments as? Bool else {
        result(FlutterMethodNotImplemented)
        return
      }
      self?.enable(on)
      result(nil)
    }
    let names: [(Notification.Name, AnyObject?)] = [
      (NSApplication.didBecomeActiveNotification, nil),
      (NSApplication.didResignActiveNotification, nil),
      (NSWindow.didBecomeKeyNotification, window),
      (NSWindow.didResignKeyNotification, window),
    ]
    for (name, object) in names {
      observers.append(NotificationCenter.default.addObserver(forName: name, object: object, queue: .main) {
        [weak self] _ in self?.refresh()
      })
    }
  }

  private func enable(_ on: Bool) {
    guard on != enabled else { return }
    enabled = on
    var address = Self.address(kAudioHardwarePropertyProcessObjectList)
    let system = AudioObjectID(kAudioObjectSystemObject)
    if on {
      let block: AudioObjectPropertyListenerBlock = { [weak self] _, _ in self?.findApps() }
      listener = block
      let status = AudioObjectAddPropertyListenerBlock(system, &address, .main, block)
      if status != noErr { log("no audio process list (\(status))") }
      findApps()
    } else {
      if let listener { AudioObjectRemovePropertyListenerBlock(system, &address, .main, listener) }
      listener = nil
      apps = [:]
    }
    refresh()
  }

  // MARK: - 豆包's microphone

  private static func address(_ selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal,
                               mElement: kAudioObjectPropertyElementMain)
  }

  private static func number(_ object: AudioObjectID, _ selector: AudioObjectPropertySelector) -> UInt32? {
    var a = address(selector), value: UInt32 = 0, size = UInt32(MemoryLayout<UInt32>.size)
    return AudioObjectGetPropertyData(object, &a, 0, nil, &size, &value) == noErr ? value : nil
  }

  private static func bundle(_ object: AudioObjectID) -> String {
    var a = address(kAudioProcessPropertyBundleID), value: Unmanaged<CFString>?
    var size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
    guard AudioObjectGetPropertyData(object, &a, 0, nil, &size, &value) == noErr else { return "" }
    return (value?.takeRetainedValue() as String?) ?? ""
  }

  private static func path(_ pid: pid_t) -> String {
    var buffer = [CChar](repeating: 0, count: Int(MAXPATHLEN) * 4)
    return proc_pidpath(pid, &buffer, UInt32(buffer.count)) > 0 ? String(cString: buffer) : ""
  }

  /// The process list changed: 豆包 comes into it with its first use of the microphone.
  private func findApps() {
    guard enabled else { return }
    let system = AudioObjectID(kAudioObjectSystemObject)
    var a = Self.address(kAudioHardwarePropertyProcessObjectList), size: UInt32 = 0
    var ids: [AudioObjectID] = []
    if AudioObjectGetPropertyDataSize(system, &a, 0, nil, &size) == noErr, size > 0 {
      ids = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
      guard AudioObjectGetPropertyData(system, &a, 0, nil, &size, &ids) == noErr else { return }
      ids = Array(ids.prefix(Int(size) / MemoryLayout<AudioObjectID>.size))
    }
    var now: [AudioObjectID: String] = [:]
    for id in ids {
      let bundle = Self.bundle(id)
      let path = Self.number(id, kAudioProcessPropertyPID).map { Self.path(pid_t(bitPattern: $0)) } ?? ""
      guard isDictationApp(bundle: bundle, path: path) else { continue }
      now[id] = bundle.isEmpty ? (path as NSString).lastPathComponent : bundle
      if apps[id] == nil { log("found \(now[id]!)") }
    }
    apps = now
    refresh()
    if timer != nil { tick() }
  }

  private var recording: Bool {
    apps.keys.contains { Self.number($0, kAudioProcessPropertyIsRunningInput) == 1 }
  }

  // MARK: - Watching

  private func refresh() {
    let now = enabled && NSApp.isActive && window?.isKeyWindow == true
    if now != front {
      front = now
      clip.resume(recording: now && recording, count: NSPasteboard.general.changeCount)
      if !now { channel.invokeMethod("stop", arguments: nil) }
    }
    let wanted = front && (!apps.isEmpty || clip.waiting)
    if wanted, timer == nil {
      let t = Timer(timeInterval: 0.1, repeats: true) { [weak self] _ in self?.tick() }
      RunLoop.main.add(t, forMode: .common)
      timer = t
    } else if !wanted {
      timer?.invalidate()
      timer = nil
    }
  }

  private func tick() {
    let now = ProcessInfo.processInfo.systemUptime
    let events = clip.tick(at: now, recording: recording, count: NSPasteboard.general.changeCount,
                           own: LocalPasteboard.lastOwnChange)
    for event in events {
      switch event {
      case let .started(id): channel.invokeMethod("start", arguments: ["id": id])
      case .stopped: channel.invokeMethod("stop", arguments: nil)
      case let .ready(id): read(id, at: now)
      case let .expired(id): channel.invokeMethod("drop", arguments: ["id": id, "why": "no text came"])
      }
    }
    if apps.isEmpty { refresh() }
  }

  /// Passwords, another device's clipboard, files: never a dictation's.
  private static let never: Set<String> = [
    "org.nspasteboard.ConcealedType", "com.apple.is-remote-clipboard", "public.file-url",
  ]

  private func read(_ id: Int, at now: TimeInterval) {
    let board = NSPasteboard.general
    let types = Set((board.types ?? []).map(\.rawValue))
    guard types.isDisjoint(with: Self.never) else {
      clip.refused(at: now, final: true)
      return
    }
    guard types.contains(NSPasteboard.PasteboardType.string.rawValue) else {
      clip.refused(at: now, final: false)
      return
    }
    // Before the read: macOS may ask the user about it, and that takes the keys (and this recording) away.
    clip.taken()
    if #available(macOS 15.4, *), board.accessBehavior == .alwaysDeny {
      channel.invokeMethod("paste_access", arguments: ["denied": true])
      channel.invokeMethod("drop", arguments: ["id": id, "why": "paste denied"])
      return
    }
    guard let text = board.string(forType: .string),
          !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
      channel.invokeMethod("drop", arguments: ["id": id, "why": "empty or not allowed"])
      return
    }
    channel.invokeMethod("text", arguments: ["id": id, "text": text])
    if #available(macOS 15.4, *), board.accessBehavior == .ask {
      channel.invokeMethod("paste_access", arguments: ["denied": false])
    }
  }

  private func log(_ line: String) { channel.invokeMethod("log", arguments: ["line": line]) }
}
