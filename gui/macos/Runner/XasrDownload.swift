#if RAPP_SPEECH_XASR
import Foundation
#if canImport(RappSession)
import RappSession
#endif
#if os(iOS)
import Network
import UIKit
#endif

/// Downloads the X-ASR model from where rapphub.com redirects to (`xasr_pack_info`), checks its size and SHA-256,
/// and has rust/speech-xasr unpack it into the model directory (X-ASR design 2026-12-08). Only the user starts one.
/// The downloaded file is deleted on every path and unpack's `.tmp` directory on every failure. A source can be slow:
/// what a broken attempt got is handed on (`Failure.resume`) for 重试 to go on from.
///
/// iOS hands the download to the system (a background session): it goes on with the phone locked, the app in the
/// background or ended by the system, and a later launch takes it over (`.adopt`). The system does not wake the app for
/// it: unpacking needs more memory than a background app gets, so that waits until the app is in front anyway. Only
/// over Wi-Fi or wired networks (not cellular, not Low Data Mode). macOS downloads in the app and has no limit.
final class XasrDownload: NSObject, URLSessionDownloadDelegate {
  /// Why an attempt failed: `code` for 「语音识别」 (`XasrStatus.Model.failed`), `detail` for the log.
  struct Failure {
    let code: String
    let detail: String
    /// URLSession's data to go on from, when the connection broke midway.
    var resume: Data?
  }

  enum Start {
    /// From the start, or from `resume`.
    case fresh
    /// The download an earlier run of the app left with the system (`isPending`).
    case adopt
    /// An earlier run downloaded it all (`XasrPaths.part`) and ended before unpacking.
    case unpack
  }

  private let pack: XasrPack
  private let paths: XasrPaths
  /// Main thread, once: nil when the model is unpacked, else why not.
  private let done: (Failure?) -> Void
  /// Main thread: bytes so far, at most 4 times a second, then `unpacking` once the body is in.
  var progress: (Int64) -> Void = { _ in }
  var unpacking: () -> Void = {}
  /// Delegate queue: when `progress` was last sent.
  private var sentAt: TimeInterval = 0
  private var session: URLSession?
  /// URLSession delegate queue state (one serial queue).
  private var failure: Failure?
  private var moved = false
  private var ended = false
  private let resume: Data?
  /// How many attempts failed before: each starts from another source.
  private let attempt: Int

  init(pack: XasrPack, paths: XasrPaths, resume: Data?, attempt: Int, done: @escaping (Failure?) -> Void) {
    self.pack = pack
    self.paths = paths
    self.resume = resume
    self.attempt = attempt
    self.done = done
  }

  /// The session's settings: no cache; macOS: no waiting for a network, 30 s without data ends it; iOS: the system's
  /// own download, no cellular.
  static func configuration() -> URLSessionConfiguration {
    #if os(iOS)
    let c = URLSessionConfiguration.background(withIdentifier: "com.rapphub.rapp.xasr")
    c.isDiscretionary = false
    c.sessionSendsLaunchEvents = false
    c.allowsExpensiveNetworkAccess = false
    c.allowsConstrainedNetworkAccess = false
    c.timeoutIntervalForResource = 24 * 60 * 60
    #else
    let c = URLSessionConfiguration.ephemeral
    c.waitsForConnectivity = false
    c.timeoutIntervalForRequest = 30
    c.timeoutIntervalForResource = 3 * 60 * 60
    #endif
    c.requestCachePolicy = .reloadIgnoringLocalCacheData
    c.urlCache = nil
    return c
  }

  /// At launch: deletes what a killed download or unpack left, except a whole `.part`, which `.unpack` takes.
  static func clean(_ paths: XasrPaths, _ pack: XasrPack?) {
    let fm = FileManager.default
    if pack?.isWhole(paths.part) != true { try? fm.removeItem(at: paths.part) }
    try? fm.removeItem(at: paths.whole)
    try? fm.removeItem(at: paths.tmp)
    #if os(iOS)
    // Versions up to 0.15.155 downloaded in the app: one killed midway left its file here.
    let temp = fm.temporaryDirectory
    for name in (try? fm.contentsOfDirectory(atPath: temp.path)) ?? [] where name.hasPrefix("CFNetworkDownload_") {
      try? fm.removeItem(at: temp.appendingPathComponent(name))
    }
    #endif
  }

  /// The system has, or had, a download of ours whose end no run of the app has seen yet (iOS).
  static func isPending(_ paths: XasrPaths) -> Bool { FileManager.default.fileExists(atPath: paths.pending.path) }

  func start(_ how: Start) {
    switch how {
    case .unpack:
      return unpack()
    case .adopt:
      let session = open()
      session.getAllTasks { [self] tasks in
        if let n = tasks.first?.countOfBytesReceived { DispatchQueue.main.async { [self] in progress(n) } }
        guard tasks.isEmpty else { return }
        // It ended without us, and the session is about to say how. If not, it is lost.
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [self] in
          session.delegateQueue.addOperation { [self] in
            guard !ended else { return }
            failure = Failure(code: "stopped", detail: "the system no longer has the download")
            session.invalidateAndCancel()
          }
        }
      }
    case .fresh:
      #if os(iOS)
      // The system's downloads wait for a network they may use instead of failing, so that is looked at first.
      watchPath { [self] why in
        if let why { return finish(Failure(code: why, detail: "no network to download over", resume: resume)) }
        try? FileManager.default.createDirectory(
          at: paths.pending.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? Data().write(to: paths.pending)
        run()
      }
      #else
      run()
      #endif
    }
    #if os(iOS)
    DispatchQueue.main.async { [self] in watchStall() }
    #endif
  }

  private func run() {
    let session = open()
    let task = resume.map { session.downloadTask(withResumeData: $0) }
      ?? session.downloadTask(with: pack.url(attempt: attempt, cn: onChinaTime()))
    task.countOfBytesClientExpectsToReceive = pack.size
    task.resume()
  }

  private func open() -> URLSession {
    let queue = OperationQueue()
    queue.maxConcurrentOperationCount = 1
    queue.name = "rapp.speech.xasr.download"
    // The session keeps this object alive until it is invalidated (didCompleteWithError).
    let session = URLSession(configuration: Self.configuration(), delegate: self, delegateQueue: queue)
    self.session = session
    return session
  }

  #if os(iOS)
  // MARK: - iOS: the network, and a source that stops sending

  private let monitor = NWPathMonitor()
  /// Main thread.
  private var refused: String?
  private var stall: Timer?
  private var active: NSObjectProtocol?
  private var movedAt = ProcessInfo.processInfo.systemUptime
  /// Delegate queue: this attempt has got something; main thread sets `stalled` before it cancels.
  private var got = false
  private var stalled: String?

  /// Why the network may not be used (`network`: none, `wifi`: not Wi-Fi), or nil: to `first` once, then in `refused`.
  private func watchPath(_ first: @escaping (String?) -> Void) {
    var told = false
    monitor.pathUpdateHandler = { [weak self] path in
      let why = path.status != .satisfied ? "network" : path.isExpensive || path.isConstrained ? "wifi" : nil
      self?.refused = why
      if !told {
        told = true
        first(why)
      }
    }
    monitor.start(queue: .main)
  }

  /// With the app in front, a minute without a byte ends the attempt, so that the row can say so and offer 重试. In the
  /// background the system goes on trying.
  private func watchStall() {
    guard stall == nil, !over else { return }
    if monitor.pathUpdateHandler == nil { watchPath { _ in } }
    active = NotificationCenter.default.addObserver(
      forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
    ) { [weak self] _ in self?.movedAt = ProcessInfo.processInfo.systemUptime }
    movedAt = ProcessInfo.processInfo.systemUptime
    stall = Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { [weak self] _ in
      guard let self, UIApplication.shared.applicationState == .active, self.stalled == nil,
            ProcessInfo.processInfo.systemUptime - self.movedAt > 60 else { return }
      self.stalled = self.refused ?? "source"
      self.session?.getAllTasks { tasks in
        for case let t as URLSessionDownloadTask in tasks { t.cancel(byProducingResumeData: { _ in }) }
      }
    }
  }

  /// Main thread: nothing left to watch.
  private var over = false
  private func stopWatching() {
    over = true
    stall?.invalidate()
    stall = nil
    active.map(NotificationCenter.default.removeObserver)
    active = nil
    monitor.cancel()
  }

  /// Calls `go` once the app is in front (main thread).
  private func inFront(_ go: @escaping () -> Void) {
    DispatchQueue.main.async {
      guard UIApplication.shared.applicationState == .background else { return go() }
      var token: NSObjectProtocol?
      token = NotificationCenter.default.addObserver(
        forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
      ) { _ in
        token.map(NotificationCenter.default.removeObserver)
        token = nil
        go()
      }
    }
  }
  #endif

  // MARK: - URLSession (delegate queue)

  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
  ) {
    if totalBytesWritten > pack.size, failure == nil {
      failure = Failure(code: "check", detail: "more than \(pack.size) bytes")
      downloadTask.cancel()
    }
    #if os(iOS)
    got = true
    #endif
    let now = ProcessInfo.processInfo.systemUptime
    guard now - sentAt >= 0.25 else { return }
    sentAt = now
    DispatchQueue.main.async { [self] in
      #if os(iOS)
      movedAt = now
      #endif
      progress(totalBytesWritten)
    }
  }

  /// The file at `location` is gone when this returns, so it moves to `.part` here.
  func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
    let status = (downloadTask.response as? HTTPURLResponse)?.statusCode ?? 0
    // 206: the rest of a resumed one; URLSession hands over the whole file.
    guard status == 200 || status == 206 else {
      failure = Failure(code: "network", detail: "HTTP \(status)")
      return
    }
    do {
      let fm = FileManager.default
      try fm.createDirectory(at: paths.part.deletingLastPathComponent(), withIntermediateDirectories: true)
      try? fm.removeItem(at: paths.part)
      try fm.moveItem(at: location, to: paths.part)
      moved = true
    } catch {
      failure = Failure(code: "disk", detail: "keeping the download: \(error.localizedDescription)")
    }
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    ended = true
    if failure == nil, let error {
      var resume = (error as NSError).userInfo[NSURLSessionDownloadTaskResumeData] as? Data
      var code = xasrFailureCode(error)
      var detail = error.localizedDescription
      #if os(iOS)
      if let stalled {
        detail = "nothing came for a minute (\(stalled))"
        code = stalled == "wifi" ? "wifi" : "network"
        // Going on from there got nothing: the next try starts over, from another source.
        if stalled == "source", self.resume != nil, !got { resume = nil }
      }
      #endif
      failure = Failure(code: code, detail: detail, resume: resume)
    }
    session.finishTasksAndInvalidate()
  }

  /// The end, once the session is gone: 重试 may then open another with the same name.
  func urlSession(_ session: URLSession, didBecomeInvalidWithError error: Error?) {
    if let failure { return finish(failure) }
    guard moved else { return finish(Failure(code: "other", detail: "no file downloaded")) }
    try? FileManager.default.removeItem(at: paths.pending)
    unpack()
  }

  // MARK: - The end

  /// `.part`, checked, becomes the model.
  private func unpack() {
    DispatchQueue.main.async { [self] in
      #if os(iOS)
      stopWatching()
      #endif
      unpacking()
    }
    // Hashing ~130 MB and unpacking take seconds: off the delegate queue, at low priority.
    let work = { [self] in
      DispatchQueue.global(qos: .utility).async { [self] in
        do {
          // Under another name from here: if this kills the app, the next launch does not walk into it again.
          try? FileManager.default.removeItem(at: paths.whole)
          try FileManager.default.moveItem(at: paths.part, to: paths.whole)
          try pack.verify(paths.whole)
        } catch {
          return finish(Failure(code: "check", detail: "\(error)"))
        }
        let why = paths.whole.path.withCString { p in
          paths.model.path.withCString { d in SpeechEngineXasr.take(xasr_unpack(p, d)) }
        }
        finish(why.map { Failure(code: "unpack", detail: "unpack: \($0)") })
      }
    }
    #if os(iOS)
    inFront(work)
    #else
    work()
    #endif
  }

  /// Ends the attempt: the downloaded file always deleted, `.tmp` too when it failed; `done` on the main thread.
  private func finish(_ why: Failure?) {
    for url in [paths.part, paths.whole, paths.pending] { try? FileManager.default.removeItem(at: url) }
    if why != nil { try? FileManager.default.removeItem(at: paths.tmp) }
    DispatchQueue.main.async { [self] in
      #if os(iOS)
      stopWatching()
      #endif
      session = nil
      done(why)
    }
  }
}
#endif
