import XCTest
@testable import RappSession

final class SpeechXasrTests: XCTestCase {
  static let digest = "fa5f63d618e5a01526e275a358bb7772e403f84808a4769fba52cffd8160bf74"
  let info = "https://download.example/pack.tar.bz2\n133895136\n" + SpeechXasrTests.digest.uppercased()

  func testPackParsesTheLibrarysInfo() {
    let p = XasrPack(info: info)
    XCTAssertEqual(p?.url.absoluteString, "https://download.example/pack.tar.bz2")
    XCTAssertEqual(p?.size, 133_895_136)
    XCTAssertEqual(p?.sha256, Self.digest)
    XCTAssertEqual(p?.roomNeeded, 4 * 133_895_136)
  }

  func testEachFailedTryAsksForAnotherSource() {
    let p = XasrPack(info: info)!
    XCTAssertEqual(p.url(attempt: 0, cn: false), p.url)
    XCTAssertEqual(p.url(attempt: 2, cn: false).absoluteString, "https://download.example/pack.tar.bz2?n=2")
    XCTAssertEqual(p.url(attempt: 0, cn: true).absoluteString, "https://download.example/pack.tar.bz2?cn=1")
    XCTAssertEqual(p.url(attempt: 2, cn: true).absoluteString, "https://download.example/pack.tar.bz2?cn=1&n=2")
  }

  func testChinaTimeIsTheMainlandsOnly() {
    for zone in ["Asia/Shanghai", "Asia/Urumqi", "PRC"] { XCTAssertTrue(onChinaTime(zone), zone) }
    for zone in ["Asia/Hong_Kong", "Asia/Taipei", "Asia/Singapore", "GMT", ""] { XCTAssertFalse(onChinaTime(zone), zone) }
  }

  func testPackRejectsBadInfo() {
    XCTAssertNil(XasrPack(info: ""))
    XCTAssertNil(XasrPack(info: "https://x/a\nbig\nabc"))
    XCTAssertNil(XasrPack(info: "https://x/a\n0\n\(Self.digest)"))
    XCTAssertNil(XasrPack(info: "https://x/a\n10"))
    XCTAssertNil(XasrPack(info: "http://x/a\n10\n\(Self.digest)"), "only https")
    XCTAssertNil(XasrPack(info: "https://x/a\n10\n\(Self.digest.dropLast())!"))
  }

  func testPathsSitNextToEachOtherInLocal() {
    let p = XasrPaths(localDir: "/data/local")
    XCTAssertEqual(p.model.path, "/data/local/x-asr")
    XCTAssertEqual(p.part.path, "/data/local/x-asr.part")
    XCTAssertEqual(p.whole.path, "/data/local/x-asr.whole")
    XCTAssertEqual(p.pending.path, "/data/local/x-asr.pending")
    // rust/speech-xasr pack.rs: `dir.with_extension("tmp")`.
    XCTAssertEqual(p.tmp.path, "/data/local/x-asr.tmp")
    XCTAssertEqual(p.old.map(\.lastPathComponent), ["wx-asr", "wx-asr.part", "wx-asr.tmp"])
  }

  // MARK: - What a press and a launch start

  func testLoadsOnlyWhatIsThereAndIdle() {
    XCTAssertTrue(XasrPlan.load(loaded: false, busy: false, filesPresent: true))
    XCTAssertFalse(XasrPlan.load(loaded: false, busy: false, filesPresent: false))
    XCTAssertFalse(XasrPlan.load(loaded: true, busy: false, filesPresent: true))
    XCTAssertFalse(XasrPlan.load(loaded: false, busy: true, filesPresent: true))
  }

  // MARK: - Checking a download

  func temp(_ bytes: [UInt8]) throws -> URL {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent("xasr-\(UUID().uuidString).part")
    try Data(bytes).write(to: url)
    addTeardownBlock { try? FileManager.default.removeItem(at: url) }
    return url
  }

  static let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"

  func testSha256OfAFile() throws {
    XCTAssertEqual(try sha256Hex(ofFile: temp(Array("abc".utf8))), Self.abc)
    XCTAssertEqual(try sha256Hex(ofFile: temp([])), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
    // Longer than one read.
    let big = [UInt8](repeating: 7, count: (1 << 20) + 3)
    XCTAssertEqual(try sha256Hex(ofFile: temp(big)).count, 64)
  }

  func testVerifyChecksSizeThenHash() throws {
    let abc = XasrPack(info: "https://x/a\n3\n\(Self.abc)")!
    XCTAssertNoThrow(try abc.verify(temp(Array("abc".utf8))))
    XCTAssertThrowsError(try abc.verify(temp(Array("abd".utf8)))) {
      XCTAssertEqual($0 as? XasrPackError, .sha256Mismatch)
    }
    XCTAssertThrowsError(try abc.verify(temp(Array("abcd".utf8)))) {
      XCTAssertEqual($0 as? XasrPackError, .wrongSize(4))
    }
  }

  // MARK: - What 「语音识别」 shows

  func status(loaded: Bool = false, loading: Bool = false, received: Int64? = nil,
              unpacking: Bool = false, files: Bool = false, failure: String? = nil, short: Bool = false) -> XasrStatus {
    XasrStatus.of(loaded: loaded, loading: loading, received: received, unpacking: unpacking,
                filesPresent: files, failure: failure, diskShort: short, size: 100)
  }

  func testStatusEngineIsTheModelOnlyOnceLoaded() {
    XCTAssertEqual(status(loaded: true), XasrStatus(engine: .xasr, model: .ready, size: 100))
    XCTAssertEqual(status().engine, .apple)
    XCTAssertEqual(status(loading: true, files: true).engine, .apple)
  }

  func testStatusModelStates() {
    XCTAssertEqual(status().model, .missing)
    XCTAssertEqual(status(received: 40).model, .downloading(received: 40, total: 100))
    XCTAssertEqual(status(received: 100, unpacking: true).model, .unpacking)
    XCTAssertEqual(status(loading: true, files: true).model, .loading)
    XCTAssertEqual(status(files: true).model, .loading, "files there are loaded at launch and by the next press")
    XCTAssertEqual(status(failure: "wifi").model, .failed("wifi"))
    XCTAssertEqual(status(short: true).model, .diskShort)
  }

  func testStatusARunningDownloadHidesTheLastFailure() {
    XCTAssertEqual(status(received: 0, failure: "network").model, .downloading(received: 0, total: 100))
  }

  func testStatusChannelMap() {
    let d = status(received: 40).channel
    XCTAssertEqual(d["engine"] as? String, "apple")
    XCTAssertEqual(d["model"] as? String, "downloading")
    XCTAssertEqual(d["received"] as? Int64, 40)
    XCTAssertEqual(d["total"] as? Int64, 100)
    XCTAssertEqual(d["size"] as? Int64, 100)
    let f = status(failure: "check").channel
    XCTAssertEqual(f["model"] as? String, "failed")
    XCTAssertEqual(f["error"] as? String, "check")
    XCTAssertEqual(status(loaded: true).channel["engine"] as? String, "xasr")
    XCTAssertEqual(d["kind"] as? String, "xasr")
    XCTAssertEqual(status(short: true).channel["model"] as? String, "disk_short")
  }

  func testWholeGoesByTheSize() throws {
    let p = XasrPack(info: "https://x/a\n3\n\(Self.abc)")!
    XCTAssertTrue(p.isWhole(try temp([1, 2, 3])))
    XCTAssertFalse(p.isWhole(try temp([1, 2])))
    XCTAssertFalse(p.isWhole(URL(fileURLWithPath: "/nonexistent")))
  }

  func testFailureCodes() {
    XCTAssertEqual(xasrFailureCode(URLError(.cancelled)), "stopped")
    XCTAssertEqual(xasrFailureCode(URLError(.timedOut)), "network")
    XCTAssertEqual(xasrFailureCode(XasrPackError.sha256Mismatch), "other")
  }
}
