#if RAPP_SPEECH_XASR
import Foundation
#if canImport(RappSession)
import RappSession
#endif

/// Downloads the X-ASR model from where rapphub.com redirects to (`xasr_pack_info`), checks its size and SHA-256,
/// and has rust/speech-xasr unpack it into the model directory (X-ASR design 2026-12-08). Only the user starts one.
/// The `.part` file is deleted on every path and unpack's `.tmp` directory on every failure; a body longer than the
/// pack fails at once. A source can be slow: what a broken attempt got is handed on (`Failure.resume`) for 重试 to go
/// on from. iOS downloads only over Wi-Fi or wired networks (not cellular, not Low Data Mode). macOS has no limit.
final class XasrDownload: NSObject, URLSessionDownloadDelegate {
  /// Why an attempt failed: `code` for 「语音识别」 (`XasrStatus.Model.failed`), `detail` for the log.
  struct Failure {
    let code: String
    let detail: String
    /// URLSession's data to go on from, when the connection broke midway.
    var resume: Data?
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
  private var tooBig = false
  private var failure: Failure?
  private var moved = false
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

  /// The session's settings: no cache, no waiting for a network, 30 s without data ends it; iOS: no cellular.
  static func configuration() -> URLSessionConfiguration {
    let c = URLSessionConfiguration.ephemeral
    c.requestCachePolicy = .reloadIgnoringLocalCacheData
    c.urlCache = nil
    c.waitsForConnectivity = false
    c.timeoutIntervalForRequest = 30
    c.timeoutIntervalForResource = 3 * 60 * 60
    #if os(iOS)
    c.allowsExpensiveNetworkAccess = false
    c.allowsConstrainedNetworkAccess = false
    #endif
    return c
  }

  /// Deletes what a failed or killed download leaves: the `.part` file and unpack's `.tmp` directory.
  static func clean(_ paths: XasrPaths) {
    try? FileManager.default.removeItem(at: paths.part)
    try? FileManager.default.removeItem(at: paths.tmp)
  }

  func start() {
    let queue = OperationQueue()
    queue.maxConcurrentOperationCount = 1
    queue.name = "rapp.speech.xasr.download"
    // The session keeps this object alive until it is invalidated (didCompleteWithError).
    let session = URLSession(configuration: Self.configuration(), delegate: self, delegateQueue: queue)
    self.session = session
    (resume.map { session.downloadTask(withResumeData: $0) } ?? session.downloadTask(with: pack.url(attempt: attempt))).resume()
  }

  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
  ) {
    if totalBytesWritten > pack.size, !tooBig {
      tooBig = true
      downloadTask.cancel()
    }
    let now = ProcessInfo.processInfo.systemUptime
    guard now - sentAt >= 0.25 else { return }
    sentAt = now
    DispatchQueue.main.async { [self] in progress(totalBytesWritten) }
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
    session.finishTasksAndInvalidate()
    if tooBig { return finish(Failure(code: "check", detail: "more than \(pack.size) bytes")) }
    if let failure { return finish(failure) }
    if let error {
      let resume = (error as NSError).userInfo[NSURLSessionDownloadTaskResumeData] as? Data
      return finish(Failure(code: xasrFailureCode(error), detail: error.localizedDescription, resume: resume))
    }
    guard moved else { return finish(Failure(code: "other", detail: "no file downloaded")) }
    DispatchQueue.main.async { [self] in unpacking() }
    // Hashing ~130 MB and unpacking take seconds: off the delegate queue, at low priority.
    DispatchQueue.global(qos: .utility).async { [self] in
      do {
        try pack.verify(paths.part)
      } catch {
        return finish(Failure(code: "check", detail: "\(error)"))
      }
      let why = paths.part.path.withCString { p in
        paths.model.path.withCString { d in SpeechEngineXasr.take(xasr_unpack(p, d)) }
      }
      finish(why.map { Failure(code: "unpack", detail: "unpack: \($0)") })
    }
  }

  /// Ends the attempt: `.part` always deleted, `.tmp` too when it failed; `done` on the main thread.
  private func finish(_ why: Failure?) {
    try? FileManager.default.removeItem(at: paths.part)
    if why != nil { try? FileManager.default.removeItem(at: paths.tmp) }
    DispatchQueue.main.async { [self] in
      session = nil
      done(why)
    }
  }
}
#endif
