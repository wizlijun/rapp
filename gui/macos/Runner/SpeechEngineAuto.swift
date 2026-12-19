#if RAPP_SPEECH_XASR
import Foundation
import RappSession

/// The default build's recogniser (X-ASR design 2026-12-08): the X-ASR offline model once the user has downloaded it,
/// the system's recognisers (SpeechEngineApple) until then. The model is never shipped and never downloaded unasked:
/// 全局设置's 「语音识别」 row shows `XasrStatus` (RappSession, tested there), its 下载 / 重试 starts the download
/// (`downloadModel`) and its 删除 takes the model away again (`deleteModel`).
final class SpeechEngineAuto: SpeechEngine {
  weak var plugin: SpeechPlugin? {
    didSet {
      apple.plugin = plugin
      xasr.plugin = plugin
      xasr.loadEnded = { [weak self] ok in
        guard let self else { return }
        // Files that do not load are deleted (SpeechEngineXasr): 重试 downloads them again.
        if !ok { self.failure = "load" }
        self.changed()
      }
    }
  }

  private let apple = SpeechEngineApple()
  private let xasr = SpeechEngineXasr()
  private let pack = SpeechEngineXasr.take(xasr_pack_info()).flatMap(XasrPack.init(info:))
  private var paths: XasrPaths?
  private var download: XasrDownload?
  /// The engine of the latest press.
  private lazy var current: SpeechEngine = apple
  /// For 「语音识别」: bytes of the running download, its unpacking, the last attempt's failure code (cleared when
  /// another starts), and whether the last space check found too little.
  private var received: Int64?
  private var unpacking = false
  private var failure: String?
  private var diskShort = false
  /// What the last broken download got: 重试 goes on from there.
  private var resume: Data?
  /// Failed downloads that cannot go on: the next one asks for another source.
  private var attempt = 0

  var name: String { current.name }
  var finalGrace: TimeInterval { current.finalGrace }
  /// Dart reads it once, at launch, before knowing which engine a press will get: the model's longer wait
  /// wherever it may be used. The system's recogniser still sends its final within its own 0.9 s.
  var dartWait: TimeInterval { xasr.dartWait }
  /// Dart reads these once too. `denied`: the system's recogniser needs more permissions than the model.
  var deniedText: String { apple.deniedText }
  var unavailableText: String { apple.unavailableText }

  func prepare(localDir: String?) {
    apple.prepare(localDir: localDir)
    xasr.prepare(localDir: localDir)
    guard let localDir, paths == nil else { return }
    let paths = XasrPaths(localDir: localDir)
    self.paths = paths
    // What a download killed with the app (or a failed unpack) left behind, and WeChat's model from older versions.
    if download == nil { XasrDownload.clean(paths, pack) }
    for url in paths.old { try? FileManager.default.removeItem(at: url) }
    loadIfThere()
    // A download the user started before the app ended: finished since, or still going on (iOS).
    guard let pack, !busy, !xasr.isLoaded, !present(paths) else { return }
    if pack.isWhole(paths.part) {
      startDownload(pack, paths, .unpack)
    } else if XasrDownload.isPending(paths) {
      startDownload(pack, paths, .adopt)
    }
  }

  func pressed() {
    current = xasr.isLoaded ? xasr : apple
    loadIfThere()
  }

  func status() -> [String: Any] {
    guard let pack else { return ["engine": apple.name] }
    return XasrStatus.of(
      loaded: xasr.isLoaded, loading: xasr.isLoading, received: received, unpacking: unpacking,
      filesPresent: paths.map(present) ?? false, failure: failure, diskShort: diskShort, size: pack.size
    ).channel
  }

  /// 下载 / 重试; never while a load or download runs.
  func downloadModel() {
    guard let pack, let paths, !xasr.isLoaded, !busy else { return }
    if present(paths) { return startLoad() }
    guard Self.room(for: pack, in: paths) else {
      log("voice xasr: too little free space for the \(pack.size / 1_000_000) MB speech pack; no download")
      return noRoom()
    }
    startDownload(pack, paths, .fresh)
  }

  /// 删除: the system's recogniser from the next press on.
  func deleteModel() {
    guard xasr.isLoaded, !busy else { return }
    xasr.unload()
    log("voice xasr: model deleted")
    changed()
  }

  func access() -> SpeechAccess { current.access() }
  func askAccess(then: @escaping () -> Void) { current.askAccess(then: then) }

  func start(_ gen: Int, hotwords: [String], pressedAt: TimeInterval, reply: @escaping (String) -> Void) {
    current.start(gen, hotwords: hotwords, pressedAt: pressedAt, reply: reply)
  }

  // MARK: - Model

  private var busy: Bool { xasr.isLoading || download != nil }

  private func present(_ paths: XasrPaths) -> Bool {
    var dir: ObjCBool = false
    return FileManager.default.fileExists(atPath: paths.model.path, isDirectory: &dir) && dir.boolValue
  }

  private func loadIfThere() {
    guard let paths, XasrPlan.load(loaded: xasr.isLoaded, busy: busy, filesPresent: present(paths)) else { return }
    startLoad()
  }

  private func startLoad() {
    failure = nil
    xasr.load()
    changed()
  }

  private func noRoom() {
    diskShort = true
    changed()
  }

  private func startDownload(_ pack: XasrPack, _ paths: XasrPaths, _ how: XasrDownload.Start) {
    log("voice xasr: downloading the speech pack (\(how), \(pack.size / 1_000_000) MB); the system's recogniser until it is in")
    let t0 = ProcessInfo.processInfo.systemUptime
    let job = XasrDownload(pack: pack, paths: paths, resume: resume, attempt: attempt) { [weak self] why in
      guard let self else { return }
      self.download = nil
      self.received = nil
      self.unpacking = false
      let s = Int((ProcessInfo.processInfo.systemUptime - t0).rounded())
      if let why {
        self.failure = why.code
        self.resume = why.resume
        if why.resume == nil, why.code != "wifi", why.code != "stopped" { self.attempt += 1 }
        self.changed()
        return self.log("voice xasr: download failed after \(s)s: \(why.detail)\(why.resume == nil ? "" : "; Retry goes on from there")")
      }
      self.log("voice xasr: speech pack downloaded and unpacked in \(s)s")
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
    resume = nil
    failure = nil
    diskShort = false
    changed()
    job.start(how)
  }

  private func changed() { plugin?.statusChanged() }

  /// Whether the disk has `pack.roomNeeded` free; a failed lookup does not block the download (as on Android).
  private static func room(for pack: XasrPack, in paths: XasrPaths) -> Bool {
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
