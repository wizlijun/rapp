#if RAPP_SPEECH_WX
import Foundation
#if canImport(RappSession)
import RappSession
#endif

/// Downloads WeChat's official speech pack from its own address (`wx_pack_info`), checks its size and MD5, and has
/// rust/speech-wx unpack it into the model directory (official design §5). Ported from Android's WxDownload.kt:
/// one attempt, no resume; the `.part` file is deleted on every path and unpack's `.tmp` directory on every
/// failure; a body longer than the pack fails at once. iOS downloads only over Wi-Fi or wired networks (not
/// cellular, not Low Data Mode); there a cellular attempt fails and the next press tries again. macOS has no limit.
final class WxDownload: NSObject, URLSessionDownloadDelegate {
  private let pack: WxPack
  private let paths: WxPaths
  /// Main thread, once: nil when the model is unpacked, else why not.
  private let done: (String?) -> Void
  private var session: URLSession?
  /// URLSession delegate queue state (one serial queue).
  private var tooBig = false
  private var failure: String?
  private var moved = false

  init(pack: WxPack, paths: WxPaths, done: @escaping (String?) -> Void) {
    self.pack = pack
    self.paths = paths
    self.done = done
  }

  /// The session's settings: no cache, no waiting for a network, 30 s without data ends it; iOS: no cellular.
  static func configuration() -> URLSessionConfiguration {
    let c = URLSessionConfiguration.ephemeral
    c.requestCachePolicy = .reloadIgnoringLocalCacheData
    c.urlCache = nil
    c.waitsForConnectivity = false
    c.timeoutIntervalForRequest = 30
    c.timeoutIntervalForResource = 60 * 60
    #if os(iOS)
    c.allowsExpensiveNetworkAccess = false
    c.allowsConstrainedNetworkAccess = false
    #endif
    return c
  }

  /// Deletes what a failed or killed download leaves: the `.part` file and unpack's `.tmp` directory.
  static func clean(_ paths: WxPaths) {
    try? FileManager.default.removeItem(at: paths.part)
    try? FileManager.default.removeItem(at: paths.tmp)
  }

  func start() {
    let queue = OperationQueue()
    queue.maxConcurrentOperationCount = 1
    queue.name = "rapp.speech.wx.download"
    // The session keeps this object alive until it is invalidated (didCompleteWithError).
    let session = URLSession(configuration: Self.configuration(), delegate: self, delegateQueue: queue)
    self.session = session
    session.downloadTask(with: pack.url).resume()
  }

  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
  ) {
    if totalBytesWritten > pack.size, !tooBig {
      tooBig = true
      downloadTask.cancel()
    }
  }

  /// The file at `location` is gone when this returns, so it moves to `.part` here.
  func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
    let status = (downloadTask.response as? HTTPURLResponse)?.statusCode ?? 0
    guard status == 200 else {
      failure = "HTTP \(status)"
      return
    }
    do {
      let fm = FileManager.default
      try fm.createDirectory(at: paths.part.deletingLastPathComponent(), withIntermediateDirectories: true)
      try? fm.removeItem(at: paths.part)
      try fm.moveItem(at: location, to: paths.part)
      moved = true
    } catch {
      failure = "keeping the download: \(error.localizedDescription)"
    }
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    session.finishTasksAndInvalidate()
    if tooBig { return finish("more than \(pack.size) bytes") }
    if let failure { return finish(failure) }
    if let error { return finish(error.localizedDescription) }
    guard moved else { return finish("no file downloaded") }
    // Hashing ~100 MB and unpacking take seconds: off the delegate queue, at low priority.
    DispatchQueue.global(qos: .utility).async { [self] in
      do {
        try pack.verify(paths.part)
      } catch {
        return finish("\(error)")
      }
      let why = paths.part.path.withCString { p in
        paths.model.path.withCString { d in SpeechEngineWx.take(wx_unpack(p, d)) }
      }
      finish(why.map { "unpack: \($0)" })
    }
  }

  /// Ends the attempt: `.part` always deleted, `.tmp` too when it failed; `done` on the main thread.
  private func finish(_ why: String?) {
    try? FileManager.default.removeItem(at: paths.part)
    if why != nil { try? FileManager.default.removeItem(at: paths.tmp) }
    DispatchQueue.main.async { [self] in
      session = nil
      done(why)
    }
  }
}
#endif
