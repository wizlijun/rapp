import XCTest
@testable import RappSession

final class SpeechWxTests: XCTestCase {
  let info = "https://download.example/pack.apk\n102920639\n28386481EB94FF73B28EE3949C0CF690"

  func testPackParsesTheLibrarysInfo() {
    let p = WxPack(info: info)
    XCTAssertEqual(p?.url.absoluteString, "https://download.example/pack.apk")
    XCTAssertEqual(p?.size, 102_920_639)
    XCTAssertEqual(p?.md5, "28386481eb94ff73b28ee3949c0cf690")
    XCTAssertEqual(p?.roomNeeded, 3 * 102_920_639)
  }

  func testPackRejectsBadInfo() {
    XCTAssertNil(WxPack(info: ""))
    XCTAssertNil(WxPack(info: "https://x/a\nbig\nabc"))
    XCTAssertNil(WxPack(info: "https://x/a\n0\n28386481eb94ff73b28ee3949c0cf690"))
    XCTAssertNil(WxPack(info: "https://x/a\n10"))
    XCTAssertNil(WxPack(info: "http://x/a\n10\n28386481eb94ff73b28ee3949c0cf690"), "only https")
    XCTAssertNil(WxPack(info: "https://x/a\n10\nnot-hex-not-hex-not-hex-not-hex!"))
  }

  func testPathsSitNextToEachOtherInLocal() {
    let p = WxPaths(localDir: "/data/local")
    XCTAssertEqual(p.model.path, "/data/local/wx-asr")
    XCTAssertEqual(p.part.path, "/data/local/wx-asr.part")
    // rust/speech-wx pack.rs: `dir.with_extension("tmp")`.
    XCTAssertEqual(p.tmp.path, "/data/local/wx-asr.tmp")
  }

  // MARK: - Which engine a press uses, and what it starts

  func press(supported: Bool = true, loaded: Bool = false, busy: Bool = false, files: Bool = false,
             room: Bool = true) -> WxPlan.Press {
    WxPlan.press(supported: supported, loaded: loaded, busy: busy, filesPresent: files, room: { room })
  }

  func testLoadedModelServesThePress() {
    XCTAssertEqual(press(loaded: true), WxPlan.Press(engine: .wx, work: .none))
  }

  func testNoModelFallsBackAndDownloads() {
    XCTAssertEqual(press(), WxPlan.Press(engine: .apple, work: .download))
  }

  func testFilesNotYetLoadedFallBackAndLoad() {
    XCTAssertEqual(press(files: true), WxPlan.Press(engine: .apple, work: .load))
  }

  func testBusyStartsNothingMore() {
    XCTAssertEqual(press(busy: true), WxPlan.Press(engine: .apple, work: .none))
    XCTAssertEqual(press(busy: true, files: true), WxPlan.Press(engine: .apple, work: .none))
  }

  func testShortDiskDoesNotDownload() {
    XCTAssertEqual(press(room: false), WxPlan.Press(engine: .apple, work: .none))
    // Room only matters for a download.
    XCTAssertEqual(press(files: true, room: false), WxPlan.Press(engine: .apple, work: .load))
  }

  func testUnsupportedDeviceNeverTouchesWx() {
    var asked = false
    let p = WxPlan.press(supported: false, loaded: false, busy: false, filesPresent: false, room: { asked = true; return true })
    XCTAssertEqual(p, WxPlan.Press(engine: .apple, work: .none))
    XCTAssertFalse(asked)
    XCTAssertEqual(press(supported: false, files: true), WxPlan.Press(engine: .apple, work: .none))
  }

  func testRoomIsAskedOnlyForADownload() {
    var asked = 0
    _ = WxPlan.press(supported: true, loaded: true, busy: false, filesPresent: false, room: { asked += 1; return true })
    _ = WxPlan.press(supported: true, loaded: false, busy: false, filesPresent: true, room: { asked += 1; return true })
    XCTAssertEqual(asked, 0)
  }

  func testLaunchLoadsWhatIsThereButNeverDownloads() {
    XCTAssertEqual(WxPlan.launch(supported: true, loaded: false, busy: false, filesPresent: true), .load)
    XCTAssertEqual(WxPlan.launch(supported: true, loaded: false, busy: false, filesPresent: false), .none)
    XCTAssertEqual(WxPlan.launch(supported: true, loaded: true, busy: false, filesPresent: true), .none)
    XCTAssertEqual(WxPlan.launch(supported: true, loaded: false, busy: true, filesPresent: true), .none)
    XCTAssertEqual(WxPlan.launch(supported: false, loaded: false, busy: false, filesPresent: true), .none)
  }

  // MARK: - Checking a download

  func temp(_ bytes: [UInt8]) throws -> URL {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent("wx-\(UUID().uuidString).part")
    try Data(bytes).write(to: url)
    addTeardownBlock { try? FileManager.default.removeItem(at: url) }
    return url
  }

  func testMd5OfAFile() throws {
    XCTAssertEqual(try md5Hex(ofFile: temp(Array("abc".utf8))), "900150983cd24fb0d6963f7d28e17f72")
    XCTAssertEqual(try md5Hex(ofFile: temp([])), "d41d8cd98f00b204e9800998ecf8427e")
    // Longer than one read.
    let big = [UInt8](repeating: 7, count: (1 << 20) + 3)
    XCTAssertEqual(try md5Hex(ofFile: temp(big)).count, 32)
  }

  func testVerifyChecksSizeThenMd5() throws {
    let abc = WxPack(info: "https://x/a\n3\n900150983cd24fb0d6963f7d28e17f72")!
    XCTAssertNoThrow(try abc.verify(temp(Array("abc".utf8))))
    XCTAssertThrowsError(try abc.verify(temp(Array("abd".utf8)))) {
      XCTAssertEqual($0 as? WxPackError, .md5Mismatch)
    }
    XCTAssertThrowsError(try abc.verify(temp(Array("abcd".utf8)))) {
      XCTAssertEqual($0 as? WxPackError, .wrongSize(4))
    }
  }

  // MARK: - What 「语音识别」 shows

  func status(supported: Bool = true, loaded: Bool = false, loading: Bool = false, received: Int64? = nil,
              unpacking: Bool = false, files: Bool = false, failure: String? = nil, short: Bool = false) -> WxStatus {
    WxStatus.of(supported: supported, loaded: loaded, loading: loading, received: received, unpacking: unpacking,
                filesPresent: files, failure: failure, diskShort: short, size: 100)
  }

  func testStatusEngineIsWxOnlyOnceLoaded() {
    XCTAssertEqual(status(loaded: true), WxStatus(engine: .wx, model: .ready, size: 100))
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
    XCTAssertEqual(status(supported: false, loaded: true).model, .unsupported)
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
    XCTAssertEqual(status(loaded: true).channel["engine"] as? String, "wx")
    XCTAssertEqual(status(short: true).channel["model"] as? String, "disk_short")
  }

  func testFailureCodes() {
    XCTAssertEqual(wxFailureCode(URLError(.timedOut)), "network")
    XCTAssertEqual(wxFailureCode(WxPackError.md5Mismatch), "other")
  }
}
