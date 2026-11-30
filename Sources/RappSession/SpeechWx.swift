import CryptoKit
import Foundation

// The app-side rules for WeChat's offline speech model (official design,
// docs/superpowers/specs/2026-12-01-rapp-wx-official-design.md §4): which recogniser a press uses, what it starts
// in the background, where the files go and how a download is checked. The Runner's SpeechEngineAuto and
// WxDownload act on these; nothing here touches the network or the Rust library.

/// The official speech pack as rust/speech-wx's `wx_pack_info()` describes it: "{URL}\n{SIZE}\n{MD5}".
public struct WxPack: Equatable {
  public let url: URL
  /// Bytes.
  public let size: Int64
  /// Lower-case hex.
  public let md5: String

  /// Nil unless the text is an https URL, a positive size and a 32-digit hex MD5.
  public init?(info: String) {
    let parts = info.split(separator: "\n", omittingEmptySubsequences: false).map {
      $0.trimmingCharacters(in: .whitespaces)
    }
    guard parts.count == 3, let url = URL(string: parts[0]), url.scheme == "https",
          let size = Int64(parts[1]), size > 0 else { return nil }
    let md5 = parts[2].lowercased()
    guard md5.count == 32, md5.allSatisfy(\.isHexDigit) else { return nil }
    (self.url, self.size, self.md5) = (url, size, md5)
  }

  /// Free space a download needs first: the `.part` file, unpack's copy of the inner zip and the unpacked model
  /// are all on disk at once (as on Android, SpeechHostWx.roomShort).
  public var roomNeeded: Int64 { 3 * size }

  /// Throws unless `file` is exactly `size` bytes with this MD5.
  public func verify(_ file: URL) throws {
    let bytes = (try FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.int64Value ?? -1
    guard bytes == size else { throw WxPackError.wrongSize(bytes) }
    guard try md5Hex(ofFile: file) == md5 else { throw WxPackError.md5Mismatch }
  }
}

public enum WxPackError: Error, Equatable, CustomStringConvertible {
  case wrongSize(Int64)
  case md5Mismatch

  public var description: String {
    switch self {
    case .wrongSize(let n): return "downloaded \(n) bytes, not the pack's size"
    case .md5Mismatch: return "MD5 mismatch"
    }
  }
}

/// Lower-case hex MD5 of a file, read 1 MB at a time.
public func md5Hex(ofFile url: URL) throws -> String {
  let h = try FileHandle(forReadingFrom: url)
  defer { try? h.close() }
  var md5 = Insecure.MD5()
  while let chunk = try h.read(upToCount: 1 << 20), !chunk.isEmpty {
    md5.update(data: chunk)
  }
  return md5.finalize().map { String(format: "%02x", $0) }.joined()
}

/// Where the model lives in the data directory's `local` folder, and what a download leaves next to it.
public struct WxPaths: Equatable {
  /// The unpacked model (`.xnet` + `dict.decoder.utf8.txt`).
  public let model: URL
  /// The download in progress; deleted once unpacked or failed.
  public let part: URL
  /// rust/speech-wx `pack::unpack`'s work directory (`dir.with_extension("tmp")`).
  public let tmp: URL

  public init(localDir: String) {
    let local = URL(fileURLWithPath: localDir, isDirectory: true)
    model = local.appendingPathComponent("wx-asr", isDirectory: true)
    part = local.appendingPathComponent("wx-asr.part")
    tmp = local.appendingPathComponent("wx-asr.tmp", isDirectory: true)
  }
}

public enum WxPlan {
  public enum Engine: Equatable { case wx, apple }
  /// What to start in the background. `load`: read the model files that are there; `download`: fetch the pack.
  public enum Work: Equatable { case none, load, download }

  public struct Press: Equatable {
    public let engine: Engine
    public let work: Work
    public init(engine: Engine, work: Work) { (self.engine, self.work) = (engine, work) }
  }

  /// A hold-to-talk press. The model serves it only once loaded; until then the system's recogniser does, and the
  /// press starts at most one piece of background work: loading files already there, else a download (when
  /// `room` says the disk has space; asked only then). `busy`: a load or a download is under way. On a device
  /// that cannot run the model (`supported` false) nothing about it is ever started.
  public static func press(
    supported: Bool, loaded: Bool, busy: Bool, filesPresent: Bool, room: () -> Bool
  ) -> Press {
    guard supported else { return Press(engine: .apple, work: .none) }
    if loaded { return Press(engine: .wx, work: .none) }
    if busy { return Press(engine: .apple, work: .none) }
    if filesPresent { return Press(engine: .apple, work: .load) }
    return Press(engine: .apple, work: room() ? .download : .none)
  }

  /// Launch (Dart's `engine` call): load what is already there; a download waits for the first press.
  public static func launch(supported: Bool, loaded: Bool, busy: Bool, filesPresent: Bool) -> Work {
    supported && !loaded && !busy && filesPresent ? .load : .none
  }
}

/// What 全局设置's 「语音识别」 row shows (voice engine status design, 2026-12-01-rapp-voice-engine-status-design.md):
/// the engine the next press uses and where the model is. `channel` is the `rapp/speech` `status` map.
public struct WxStatus: Equatable {
  public enum Model: Equatable {
    case ready, missing, loading, unpacking, unsupported, diskShort
    case downloading(received: Int64, total: Int64)
    /// A short reason code Dart words: `wifi`, `network`, `check`, `unpack`, `load`, `disk`, `other`.
    case failed(String)
  }

  public let engine: WxPlan.Engine
  public let model: Model
  /// The pack's bytes, when known.
  public let size: Int64?

  public init(engine: WxPlan.Engine, model: Model, size: Int64?) {
    (self.engine, self.model, self.size) = (engine, model, size)
  }

  /// `received`: bytes so far while a download runs (nil: none runs); `unpacking`: the download is in and being
  /// checked and unpacked; `failure`: the last download or load failed and nothing has started since. The engine
  /// follows `WxPlan.press`: the model only once loaded.
  public static func of(
    supported: Bool, loaded: Bool, loading: Bool, received: Int64?, unpacking: Bool, filesPresent: Bool,
    failure: String?, diskShort: Bool, size: Int64?
  ) -> WxStatus {
    func apple(_ m: Model) -> WxStatus { WxStatus(engine: .apple, model: m, size: size) }
    guard supported else { return apple(.unsupported) }
    if loaded { return WxStatus(engine: .wx, model: .ready, size: size) }
    if unpacking { return apple(.unpacking) }
    if let received { return apple(.downloading(received: received, total: size ?? 0)) }
    if loading { return apple(.loading) }
    if let failure { return apple(.failed(failure)) }
    if diskShort { return apple(.diskShort) }
    // Files that are there get loaded at launch and by the next press.
    return apple(filesPresent ? .loading : .missing)
  }

  public var channel: [String: Any] {
    var m: [String: Any] = ["engine": engine == .wx ? "wx" : "apple"]
    if let size { m["size"] = size }
    switch model {
    case .ready: m["model"] = "ready"
    case .missing: m["model"] = "missing"
    case .loading: m["model"] = "loading"
    case .unpacking: m["model"] = "unpacking"
    case .unsupported: m["model"] = "unsupported"
    case .diskShort: m["model"] = "disk_short"
    case .downloading(let received, let total):
      m["model"] = "downloading"
      m["received"] = received
      m["total"] = total
    case .failed(let code):
      m["model"] = "failed"
      m["error"] = code
    }
    return m
  }
}

/// A download failure's reason code for `WxStatus.Model.failed`: an iOS download refused off Wi-Fi is `wifi`.
public func wxFailureCode(_ error: Error) -> String {
  guard let u = error as? URLError else { return "other" }
  if #available(macOS 10.15, iOS 13, *), u.networkUnavailableReason != nil { return "wifi" }
  return "network"
}
