#if RAPP_SPEECH_WX
import Foundation
import RappSession

/// The default build's recogniser (official design 2026-12-01 §4): WeChat's offline model once it is downloaded
/// and loaded, the system's recognisers (SpeechEngineApple, unchanged) until then and on devices that cannot run
/// it. The model is never shipped: the first press with no model downloads the official pack from WeChat's own
/// address in the background, that press and those during the download use the system's recogniser, and nothing
/// is shown about it. A failed download is retried by a later press, at most one attempt per press. Which engine
/// a press uses and what it starts is `WxPlan`'s (RappSession, tested there). 全局设置's 「语音识别」 row shows
/// `WxStatus` (RappSession too) and its 下载 / 重试 starts the same download at once (`downloadModel`).
final class SpeechEngineAuto: SpeechEngine {
  weak var plugin: SpeechPlugin? {
    didSet {
      apple.plugin = plugin
      wx.plugin = plugin
      wx.loadEnded = { [weak self] ok in
        guard let self else { return }
        // Files that do not load are deleted (SpeechEngineWx): 重试 downloads them again.
        if !ok { self.failure = "load" }
        self.changed()
      }
    }
  }

  private let apple = SpeechEngineApple()
  private let wx = SpeechEngineWx()
  /// The CPU runs the model's kernel (dotprod; not on A12 and older iPhones). False: wx is never touched.
  private let supported = wx_supported()
  private let pack = SpeechEngineWx.take(wx_pack_info()).flatMap(WxPack.init(info:))
  private var paths: WxPaths?
  private var download: WxDownload?
  /// The engine of the latest press.
  private lazy var current: SpeechEngine = apple
  /// For 「语音识别」: bytes of the running download, its unpacking, the last attempt's failure code (cleared when
  /// another starts), and whether the last space check found too little.
  private var received: Int64?
  private var unpacking = false
  private var failure: String?
  private var diskShort = false

  var name: String { current.name }
  var finalGrace: TimeInterval { current.finalGrace }
  /// Dart reads it once, at launch, before knowing which engine a press will get: the model's longer wait
  /// wherever it may be used. The system's recogniser still sends its final within its own 0.9 s.
  var dartWait: TimeInterval { supported ? wx.dartWait : apple.dartWait }
  /// Dart reads these once too. `denied`: the system's recogniser needs more permissions than the model.
  var deniedText: String { apple.deniedText }
  var unavailableText: String { apple.unavailableText }

  func prepare(localDir: String?) {
    apple.prepare(localDir: localDir)
    wx.prepare(localDir: localDir)
    guard let localDir, paths == nil else { return }
    let paths = WxPaths(localDir: localDir)
    self.paths = paths
    guard supported, pack != nil else {
      return log("voice: this device cannot run the offline model (no dotprod); using the system's recogniser")
    }
    // What a download killed with the app (or a failed unpack) left behind.
    if download == nil { WxDownload.clean(paths) }
    if WxPlan.launch(supported: true, loaded: wx.isLoaded, busy: busy, filesPresent: present(paths)) == .load {
      startLoad()
    }
  }

  func pressed() {
    guard supported, let pack, let paths else {
      current = apple
      return
    }
    var short = false
    let plan = WxPlan.press(
      supported: true, loaded: wx.isLoaded, busy: busy, filesPresent: present(paths),
      room: {
        short = !Self.room(for: pack, in: paths)
        return !short
      })
    current = plan.engine == .wx ? wx : apple
    switch plan.work {
    case .none:
      if short {
        log("voice wx: too little free space for the \(pack.size / 1_000_000) MB speech pack; no download")
        noRoom()
      }
    case .load:
      startLoad()
    case .download:
      startDownload(pack, paths)
    }
  }

  func status() -> [String: Any] {
    guard supported, pack != nil else { return ["engine": apple.name] }
    return WxStatus.of(
      supported: true, loaded: wx.isLoaded, loading: wx.isLoading, received: received, unpacking: unpacking,
      filesPresent: paths.map(present) ?? false, failure: failure, diskShort: diskShort, size: pack?.size
    ).channel
  }

  /// 下载 / 重试: what a press with no model would start, now; never while a load or download runs.
  func downloadModel() {
    guard supported, let pack, let paths, !wx.isLoaded, !busy else { return }
    if present(paths) { return startLoad() }
    guard Self.room(for: pack, in: paths) else {
      log("voice wx: too little free space for the \(pack.size / 1_000_000) MB speech pack; no download")
      return noRoom()
    }
    startDownload(pack, paths)
  }

  func access() -> SpeechAccess { current.access() }
  func askAccess(then: @escaping () -> Void) { current.askAccess(then: then) }

  func start(_ gen: Int, hotwords: [String], pressedAt: TimeInterval, reply: @escaping (String) -> Void) {
    current.start(gen, hotwords: hotwords, pressedAt: pressedAt, reply: reply)
  }

  // MARK: - Model

  private var busy: Bool { wx.isLoading || download != nil }

  private func present(_ paths: WxPaths) -> Bool {
    var dir: ObjCBool = false
    return FileManager.default.fileExists(atPath: paths.model.path, isDirectory: &dir) && dir.boolValue
  }

  private func startLoad() {
    failure = nil
    wx.load()
    changed()
  }

  private func noRoom() {
    diskShort = true
    changed()
  }

  private func startDownload(_ pack: WxPack, _ paths: WxPaths) {
    log("voice wx: downloading the speech pack (\(pack.size / 1_000_000) MB); the system's recogniser until it is in")
    let t0 = ProcessInfo.processInfo.systemUptime
    let job = WxDownload(pack: pack, paths: paths) { [weak self] why in
      guard let self else { return }
      self.download = nil
      self.received = nil
      self.unpacking = false
      let s = Int((ProcessInfo.processInfo.systemUptime - t0).rounded())
      if let why {
        self.failure = why.code
        self.changed()
        return self.log("voice wx: download failed after \(s)s: \(why.detail); the next press tries again")
      }
      self.log("voice wx: speech pack downloaded and unpacked in \(s)s")
      // Downloaded again when needed: not for the device's backup.
      var model = paths.model
      var values = URLResourceValues()
      values.isExcludedFromBackup = true
      try? model.setResourceValues(values)
      self.startLoad()
    }
    job.progress = { [weak self] n in
      guard let self, self.download === job, !self.unpacking else { return }
      self.received = n
      self.changed()
    }
    job.unpacking = { [weak self] in
      guard let self, self.download === job else { return }
      self.unpacking = true
      self.changed()
    }
    download = job
    received = 0
    failure = nil
    diskShort = false
    changed()
    job.start()
  }

  private func changed() { plugin?.statusChanged() }

  /// Whether the disk has `pack.roomNeeded` free; a failed lookup does not block the download (as on Android).
  private static func room(for pack: WxPack, in paths: WxPaths) -> Bool {
    let local = paths.model.deletingLastPathComponent()
    try? FileManager.default.createDirectory(at: local, withIntermediateDirectories: true)
    let key = URLResourceKey.volumeAvailableCapacityForImportantUsageKey
    guard let free = (try? local.resourceValues(forKeys: [key]))?.volumeAvailableCapacityForImportantUsage else {
      return true
    }
    return free >= pack.roomNeeded
  }

  private func log(_ line: String) { plugin?.log(line) }
}
#endif
