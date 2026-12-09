import CryptoKit
import Foundation

// The app-side rules for the X-ASR offline speech model (docs/superpowers/specs/2026-12-08-rapp-xasr-design.md):
// which recogniser a press uses, what it starts in the background, where the files go and how a download is
// checked. The Runner's SpeechEngineAuto and XasrDownload act on these; nothing here touches the network or the Rust
// library. Only the user starts a download (全局设置 → 语音识别 → 下载); a press never does.

/// The model's download as rust/speech-xasr's `xasr_pack_info()` describes it: "{URL}\n{SIZE}\n{SHA256}".
public struct XasrPack: Equatable {
  public let url: URL
  /// Bytes.
  public let size: Int64
  /// Lower-case hex.
  public let sha256: String

  /// Nil unless the text is an https URL, a positive size and a 64-digit hex SHA-256.
  public init?(info: String) {
    let parts = info.split(separator: "\n", omittingEmptySubsequences: false).map {
      $0.trimmingCharacters(in: .whitespaces)
    }
    guard parts.count == 3, let url = URL(string: parts[0]), url.scheme == "https",
          let size = Int64(parts[1]), size > 0 else { return nil }
    let sha256 = parts[2].lowercased()
    guard sha256.count == 64, sha256.allSatisfy(\.isHexDigit) else { return nil }
    (self.url, self.size, self.sha256) = (url, size, sha256)
  }

  /// Where the `attempt`th try downloads from: after a failure our site starts from another source (`?n=`). `cn`: this
  /// device is on mainland China's time (`onChinaTime`), so the copies there come first even behind a proxy (`?cn=1`).
  public func url(attempt: Int, cn: Bool) -> URL {
    var items: [URLQueryItem] = []
    if cn { items.append(URLQueryItem(name: "cn", value: "1")) }
    if attempt > 0 { items.append(URLQueryItem(name: "n", value: String(attempt % 1000))) }
    guard !items.isEmpty, var c = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return url }
    c.queryItems = items
    return c.url ?? url
  }

  /// Whether `file` is all there, by its size; `verify` still decides.
  public func isWhole(_ file: URL) -> Bool {
    (try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.int64Value == size
  }

  /// Free space a download needs first: the `.part` file, the unpacked graphs and the ones made from them are all on
  /// disk at once, 3.6 times the download (Dart's voiceModelNote says the same number).
  public var roomNeeded: Int64 { 4 * size }

  /// Throws unless `file` is exactly `size` bytes with this SHA-256.
  public func verify(_ file: URL) throws {
    let bytes = (try FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.int64Value ?? -1
    guard bytes == size else { throw XasrPackError.wrongSize(bytes) }
    guard try sha256Hex(ofFile: file) == sha256 else { throw XasrPackError.sha256Mismatch }
  }
}

public enum XasrPackError: Error, Equatable, CustomStringConvertible {
  case wrongSize(Int64)
  case sha256Mismatch

  public var description: String {
    switch self {
    case .wrongSize(let n): return "downloaded \(n) bytes, not the pack's size"
    case .sha256Mismatch: return "SHA-256 mismatch"
    }
  }
}

/// Lower-case hex SHA-256 of a file, read 1 MB at a time.
public func sha256Hex(ofFile url: URL) throws -> String {
  let h = try FileHandle(forReadingFrom: url)
  defer { try? h.close() }
  var hash = SHA256()
  while let chunk = try h.read(upToCount: 1 << 20), !chunk.isEmpty {
    hash.update(data: chunk)
  }
  return hash.finalize().map { String(format: "%02x", $0) }.joined()
}

/// Where the model lives in the data directory's `local` folder, and what a download leaves next to it.
public struct XasrPaths: Equatable {
  /// The unpacked model.
  public let model: URL
  /// The finished download until its unpacking starts. Found whole at a launch, it is unpacked then.
  public let part: URL
  /// The same file while it is checked and unpacked. Found at a launch, the app died over it: deleted, not tried again.
  public let whole: URL
  /// rust/speech-xasr `pack::unpack`'s work directory (`dir.with_extension("tmp")`).
  public let tmp: URL
  /// There while the system downloads for us (iOS), until a run of the app has seen how that ended.
  public let pending: URL
  /// WeChat's model, which versions up to 0.15.147 downloaded and nothing reads any more.
  public let old: [URL]

  public init(localDir: String) {
    let local = URL(fileURLWithPath: localDir, isDirectory: true)
    model = local.appendingPathComponent("x-asr", isDirectory: true)
    part = local.appendingPathComponent("x-asr.part")
    whole = local.appendingPathComponent("x-asr.whole")
    tmp = local.appendingPathComponent("x-asr.tmp", isDirectory: true)
    pending = local.appendingPathComponent("x-asr.pending")
    old = ["wx-asr", "wx-asr.part", "wx-asr.tmp"].map { local.appendingPathComponent($0) }
  }
}

public enum XasrPlan {
  public enum Engine: Equatable { case xasr, apple }

  /// Launch, or a hold-to-talk press the model cannot serve yet: whether to read the model files that are there.
  /// `busy`: a load or a download is under way.
  public static func load(loaded: Bool, busy: Bool, filesPresent: Bool) -> Bool {
    !loaded && !busy && filesPresent
  }
}

/// What 全局设置's 「语音识别」 row shows (voice engine status design, 2026-12-01-rapp-voice-engine-status-design.md):
/// the engine the next press uses and where the model is. `channel` is the `rapp/speech` `status` map.
public struct XasrStatus: Equatable {
  public enum Model: Equatable {
    case ready, missing, loading, unpacking, diskShort
    case downloading(received: Int64, total: Int64)
    /// A short reason code Dart words: `wifi`, `network`, `stopped`, `check`, `unpack`, `load`, `disk`, `other`.
    case failed(String)
  }

  public let engine: XasrPlan.Engine
  public let model: Model
  /// The pack's bytes, when known.
  public let size: Int64?

  public init(engine: XasrPlan.Engine, model: Model, size: Int64?) {
    (self.engine, self.model, self.size) = (engine, model, size)
  }

  /// `received`: bytes so far while a download runs (nil: none runs); `unpacking`: the download is in and being
  /// checked and unpacked; `failure`: the last download or load failed and nothing has started since. The engine
  /// is the model only once loaded, else the system's recogniser.
  public static func of(
    loaded: Bool, loading: Bool, received: Int64?, unpacking: Bool, filesPresent: Bool,
    failure: String?, diskShort: Bool, size: Int64?
  ) -> XasrStatus {
    func apple(_ m: Model) -> XasrStatus { XasrStatus(engine: .apple, model: m, size: size) }
    if loaded { return XasrStatus(engine: .xasr, model: .ready, size: size) }
    if unpacking { return apple(.unpacking) }
    if let received { return apple(.downloading(received: received, total: size ?? 0)) }
    if loading { return apple(.loading) }
    if let failure { return apple(.failed(failure)) }
    if diskShort { return apple(.diskShort) }
    // Files that are there get loaded at launch and by the next press.
    return apple(filesPresent ? .loading : .missing)
  }

  public var channel: [String: Any] {
    var m: [String: Any] = ["engine": engine == .xasr ? "xasr" : "apple", "kind": "xasr"]
    if let size { m["size"] = size }
    switch model {
    case .ready: m["model"] = "ready"
    case .missing: m["model"] = "missing"
    case .loading: m["model"] = "loading"
    case .unpacking: m["model"] = "unpacking"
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

/// Whether `zone` is one of mainland China's (and not, say, Hong Kong's or Taipei's at the same hour).
public func onChinaTime(_ zone: String = TimeZone.current.identifier) -> Bool {
  ["Asia/Shanghai", "Asia/Urumqi", "Asia/Chongqing", "Asia/Chungking", "Asia/Harbin", "Asia/Kashgar", "PRC"].contains(zone)
}

/// A download failure's reason code for `XasrStatus.Model.failed`: an iOS download refused off Wi-Fi is `wifi`, one
/// that ended because the user closed the app is `stopped`.
public func xasrFailureCode(_ error: Error) -> String {
  guard let u = error as? URLError else { return "other" }
  if u.code == .cancelled { return "stopped" }
  if #available(macOS 10.15, iOS 13, *), u.networkUnavailableReason != nil { return "wifi" }
  return "network"
}
