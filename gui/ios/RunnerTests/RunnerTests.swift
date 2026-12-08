import UniformTypeIdentifiers
import XCTest

@testable import Runner

class RunnerTests: XCTestCase {

  /// The channel's openFile opens what came from other devices, and nothing else of the data root.
  func testOnlyAFileFromAnotherDeviceIsOpened() throws {
    let fm = FileManager.default
    let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? fm.removeItem(at: root) }
    let from = root.appendingPathComponent("files/from")
    for dir in ["files/from/1/d", "files/from2", "local"] {
      try fm.createDirectory(at: root.appendingPathComponent(dir), withIntermediateDirectories: true)
    }
    for file in ["files/from/1/d/报告 1.md", "files/from2/a.md", "local/key"] {
      try Data("x".utf8).write(to: root.appendingPathComponent(file))
    }
    for (link, to) in [("in", "1/d/报告 1.md"), ("out", "../../local/key"), ("dir", "../../local")] {
      try fm.createSymbolicLink(atPath: from.appendingPathComponent(link).path, withDestinationPath: to)
    }
    func opened(_ path: String) -> String? { IosPlugin.fetched(root.path + "/" + path, in: from)?.lastPathComponent }

    for path in ["files/from/1/d/报告 1.md", "files/from/1/../1/d/报告 1.md", "files/from/in"] {
      XCTAssertEqual(opened(path), "报告 1.md", path)
    }
    for path in [
      "files/from/out", "files/from/dir/key", "files/from/../../local/key", "local/key", "files/from2/a.md",
      "files/from/1/d", "files/from", "files/from/none.md", "",
    ] {
      XCTAssertNil(opened(path), path)
    }
    XCTAssertNil(IosPlugin.fetched("", in: from))
    XCTAssertNil(IosPlugin.fetched(from.path + "/in", in: root.appendingPathComponent("none")))
  }

}

class WebPreviewTests: XCTestCase {

  private var root: URL!
  private var dir: URL { root.appendingPathComponent("w") }

  /// `w` is the page's directory, with a link that stays in it and two that lead out.
  override func setUpWithError() throws {
    let fm = FileManager.default
    root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    for dir in ["w/图 1", "w2"] {
      try fm.createDirectory(at: root.appendingPathComponent(dir), withIntermediateDirectories: true)
    }
    for file in ["w/a.html", "w/图 1/b[1].png", "w2/a.html", "key"] {
      try Data("x".utf8).write(to: root.appendingPathComponent(file))
    }
    for (link, to) in [("in", "图 1/b[1].png"), ("out", "../key"), ("up", "..")] {
      try fm.createSymbolicLink(atPath: root.appendingPathComponent("w/" + link).path, withDestinationPath: to)
    }
  }

  override func tearDown() { try? FileManager.default.removeItem(at: root) }

  func testAPageReadsOnlyFilesOfItsOwnDirectory() throws {
    func allowed(_ text: String) throws -> Bool { WebPreview.allowed(try XCTUnwrap(URL(string: text), text), in: dir) }
    let at = root.absoluteString + "/w/"
    for rest in ["a.html", "a.html?x=1#y", "%E5%9B%BE%201/b%5B1%5D.png", "in", "%E5%9B%BE%201/../a.html", "../w/a.html"] {
      XCTAssertTrue(try allowed(at + rest), rest)
    }
    for rest in ["../key", "%2e%2e/key", "..%2Fkey", "../w2/a.html", "out", "up/key", "up/w2/a.html", "", "%E5%9B%BE%201", "none.png"] {
      XCTAssertFalse(try allowed(at + rest), rest)
    }
    for url in ["https://a.cn/b.js", "http://a.cn/b.png", "HTTPS://a.cn", "data:text/plain,x", "blob:null/1-2"] {
      XCTAssertTrue(try allowed(url), url)
    }
    for url in ["file:///etc/hosts", "ftp://a.cn/b", "rapp://x", "javascript:1", "about:blank", "tel:1", "a.html"] {
      XCTAssertFalse(try allowed(url), url)
    }
  }

  /// A hardware key goes up the responders: past the session's controller, but to the end, or it is not typed into a form.
  func testKeysGoPastTheSessionBelow() throws {
    let session = try XCTUnwrap(RappViewController.current)
    let preview = WebPreview(dir.appendingPathComponent("a.html"))
    let up = expectation(description: "up")
    session.present(preview, animated: false) { up.fulfill() }
    wait(for: [up], timeout: 10)
    let above = Array(sequence(first: preview as UIResponder, next: \.next))
    XCTAssertFalse(above.contains(session))
    XCTAssertTrue(above.contains(UIApplication.shared))
    let gone = expectation(description: "gone")
    session.dismiss(animated: false) { gone.fulfill() }
    wait(for: [gone], timeout: 10)
  }
}

class AttachPickerTests: XCTestCase {

  private var root: URL!

  override func setUpWithError() throws {
    root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  }

  override func tearDown() { try? FileManager.default.removeItem(at: root) }

  /// 40 x 20 pixels as stored, the left half red and the right one blue, with EXIF `orientation`.
  private func image(_ type: UTType, orientation: Int) throws -> Data {
    let c = try XCTUnwrap(CGContext(
      data: nil, width: 40, height: 20, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    c.setFillColor(red: 1, green: 0, blue: 0, alpha: 1)
    c.fill(CGRect(x: 0, y: 0, width: 20, height: 20))
    c.setFillColor(red: 0, green: 0, blue: 1, alpha: 1)
    c.fill(CGRect(x: 20, y: 0, width: 20, height: 20))
    let out = NSMutableData()
    guard let to = CGImageDestinationCreateWithData(out, type.identifier as CFString, 1, nil) else {
      throw XCTSkip("no encoder for \(type)")
    }
    CGImageDestinationAddImage(to, try XCTUnwrap(c.makeImage()), [kCGImagePropertyOrientation: orientation] as CFDictionary)
    guard CGImageDestinationFinalize(to) else { throw XCTSkip("no encoder for \(type)") }
    return out as Data
  }

  /// Its type, its size as stored, and whether the top of what is stored is red: upright without its orientation.
  private func look(_ data: Data) throws -> (type: String, w: Int, h: Int, redOnTop: Bool) {
    let source = try XCTUnwrap(CGImageSourceCreateWithData(data as CFData, nil))
    let image = try XCTUnwrap(CGImageSourceCreateImageAtIndex(source, 0, nil))
    var px = [UInt8](repeating: 0, count: 4)
    let c = try XCTUnwrap(CGContext(
      data: &px, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB(),
      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    let top = try XCTUnwrap(image.cropping(to: CGRect(x: image.width / 2, y: image.height / 8, width: 1, height: 1)))
    c.draw(top, in: CGRect(x: 0, y: 0, width: 1, height: 1))
    return (CGImageSourceGetType(source)! as String, image.width, image.height, px[0] > 180 && px[2] < 80)
  }

  func testAHEICBecomesAnUprightJPEGOfTheSameSize() throws {
    // 6: to be turned clockwise, so the left is the top.
    let file = root.appendingPathComponent("IMG_0001.HEIC")
    try image(.heic, orientation: 6).write(to: file)
    let shown = try XCTUnwrap(UIImage(contentsOfFile: file.path)).size
    XCTAssertEqual(shown, CGSize(width: 20, height: 40))

    let made = try XCTUnwrap(AttachPicker.jpeg(from: file))
    XCTAssertEqual(made.lastPathComponent, "IMG_0001.jpg")
    XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: root.path), ["IMG_0001.jpg"])
    XCTAssertEqual(UIImage(contentsOfFile: made.path)?.size, shown)
    let now = try look(Data(contentsOf: made))
    XCTAssertEqual([now.w, now.h], [20, 40])
    XCTAssertEqual(now.type, UTType.jpeg.identifier)
    XCTAssertTrue(now.redOnTop)

    let text = root.appendingPathComponent("a.heic")
    try Data("x".utf8).write(to: text)
    XCTAssertNil(AttachPicker.jpeg(from: text))
  }

  func testAPhotoTakenAndAnImageOnTheClipboardAreUpright() throws {
    let turned = try image(.jpeg, orientation: 6)
    let photo = try look(AttachPicker.jpeg(from: XCTUnwrap(UIImage(data: turned))))
    XCTAssertEqual([photo.w, photo.h], [20, 40])
    XCTAssertTrue(photo.redOnTop)
    // A photo stays a JPEG, or becomes one; what is neither goes as a PNG.
    for (from, to) in [(UTType.jpeg, UTType.jpeg), (.heic, .jpeg), (.tiff, .png)] {
      let (data, type) = try XCTUnwrap(AttachPicker.pasted(image(from, orientation: 6)))
      let now = try look(data)
      XCTAssertEqual([now.w, now.h], [20, 40], "\(from)")
      XCTAssertEqual([type.identifier, now.type], [to.identifier, to.identifier])
      XCTAssertTrue(now.redOnTop, "\(from)")
    }
    for type in [UTType.png, .jpeg] {
      let own = try image(type, orientation: 1)
      XCTAssertEqual(AttachPicker.pasted(own)?.0, own)
      XCTAssertEqual(AttachPicker.pasted(own)?.1, type)
    }
    XCTAssertNil(AttachPicker.pasted(Data("x".utf8)))
  }

  func testNames() {
    for (suggested, type, want) in [
      ("IMG_0001", UTType.jpeg, "IMG_0001.jpg"), ("IMG_0001.HEIC", .jpeg, "IMG_0001.jpg"), ("a.jpeg", .jpeg, "a.jpeg"),
      ("IMG_2", .quickTimeMovie, "IMG_2.mov"), ("v1.2", .png, "v1.2.png"), ("a/b", .pdf, "a_b.pdf"), ("报告.pdf", .pdf, "报告.pdf"),
    ] {
      XCTAssertEqual(AttachPicker.name(suggested, type), want)
    }
    XCTAssertEqual(AttachPicker.name("Makefile", nil), "Makefile")
    for none in [nil, "", " ", ".", ".."] {
      XCTAssertNotNil(
        AttachPicker.name(none, .jpeg).range(of: #"^photo-\d{8}-\d{6}\.jpg$"#, options: .regularExpression), none ?? "nil")
    }
  }

  func testWhichRepresentationIsCopied() {
    for (ids, want) in [
      (["public.heic", "public.jpeg"], "public.jpeg"), (["public.heic"], "public.heic"),
      (["com.apple.quicktime-movie", "public.heic"], "public.heic"), (["com.apple.quicktime-movie"], "com.apple.quicktime-movie"),
      (["public.file-url", "com.adobe.pdf", "public.png"], "com.adobe.pdf"), (["public.file-url"], nil), (["public.url"], nil), ([], nil),
    ] as [([String], String?)] {
      XCTAssertEqual(AttachPicker.representation(ids), want, "\(ids)")
    }
  }

  func testWhatIsTakenOfAClipboard() {
    let text = "public.utf8-plain-text"
    for (items, hasText, want) in [
      ([], false, .nothing), ([[text]], true, .text), ([["public.url"]], true, .text), ([["public.png", text]], true, .image),
      ([["public.heic"]], false, .image), ([["public.jpeg"], ["public.jpeg"]], false, .files),
      ([["public.file-url", "public.png"]], false, .files), ([["public.file-url", text]], true, .files),
      ([["com.adobe.pdf"]], false, .files), ([["public.file-url"]], false, .nothing),
    ] as [([[String]], Bool, AttachPicker.Held)] {
      XCTAssertEqual(AttachPicker.held(items, text: hasText), want, "\(items)")
    }
  }

  private func provider(_ name: String, _ type: UTType, _ data: Data?) -> NSItemProvider {
    let p = NSItemProvider()
    p.suggestedName = name
    p.registerDataRepresentation(forTypeIdentifier: type.identifier, visibility: .all) { done in
      // The first is the last to come.
      DispatchQueue.global().asyncAfter(deadline: .now() + (name == "1" ? 0.3 : 0)) {
        done(data, data == nil ? CocoaError(.fileReadUnknown) : nil)
      }
      return nil
    }
    return p
  }

  func testACopyOfTheSystemsGoesAlsoWhenItIsRefused() throws {
    AttachPicker.limit = 4
    defer { AttachPicker.limit = 256 * 1024 * 1024 }
    var file: URL { root.appendingPathComponent("a.bin") }  // a URL keeps the size it once read
    func there() -> Bool { FileManager.default.fileExists(atPath: file.path) }
    try Data(count: 5).write(to: file)
    XCTAssertEqual(AttachPicker.copy(file, named: "a.bin"), .tooBig)
    XCTAssertTrue(there(), "not ours to delete")
    XCTAssertEqual(AttachPicker.copy(file, named: "a.bin", move: true), .tooBig)
    XCTAssertFalse(there())
    try Data(count: 4).write(to: file)
    XCTAssertEqual(AttachPicker.copy(file, named: "none/a.bin", move: true), .failed)
    XCTAssertFalse(there())
    try Data(count: 4).write(to: file)
    guard case .file(let moved) = AttachPicker.copy(file, named: "a.bin", move: true) else { return XCTFail("not moved") }
    try FileManager.default.removeItem(at: moved.deletingLastPathComponent())
    XCTAssertFalse(there())
  }

  func testFilesOnAClipboardAreCountedAndAnnounced() {
    AttachPicker.limit = 4
    defer { AttachPicker.limit = 256 * 1024 * 1024 }
    for (items, want, names) in [
      ([provider("a", .pdf, Data(count: 5))], [0, 1], []),
      ([provider("a", .pdf, Data(count: 4)), provider("b", .pdf, nil)], [1, 0], ["a.pdf"]),
    ] as [([NSItemProvider], [Int], [String])] {
      let read = expectation(description: "read")
      var told = 0
      AttachPicker.clip(items, hasText: false, text: { nil }, coming: { told += 1 }) {
        guard case .files(let got) = $0 else { return XCTFail("\($0)") }
        XCTAssertEqual([got.failed, got.tooBig], want)
        XCTAssertEqual(got.paths.map { ($0 as NSString).lastPathComponent }, names)
        got.paths.forEach { try? FileManager.default.removeItem(at: URL(fileURLWithPath: $0).deletingLastPathComponent()) }
        read.fulfill()
      }
      wait(for: [read], timeout: 10)
      XCTAssertEqual(told, 1)
    }
    let read = expectation(description: "text")
    AttachPicker.clip([provider("", .utf8PlainText, Data("x".utf8))], hasText: true, text: { "x" }, coming: { XCTFail("text") }) {
      guard case .text("x") = $0 else { return XCTFail("\($0)") }
      read.fulfill()
    }
    wait(for: [read], timeout: 10)
  }

  func testWhatWasPickedIsCopiedInOrderAndAFailureLosesNoOther() throws {
    AttachPicker.limit = 5000
    defer { AttachPicker.limit = 256 * 1024 * 1024 }
    let heic = try image(.heic, orientation: 1)
    let loaded = expectation(description: "loaded")
    var got = AttachPicker.Picked()
    AttachPicker.load([
      provider("1", .png, Data("one".utf8)), provider("2", .jpeg, nil), provider("3", .heic, heic),
      provider("4", .mpeg4Movie, Data(count: 5001)), provider("5", .mpeg4Movie, Data("five".utf8)), NSItemProvider(),
    ]) {
      got = $0
      loaded.fulfill()
    }
    wait(for: [loaded], timeout: 10)
    defer { got.paths.forEach { try? FileManager.default.removeItem(at: URL(fileURLWithPath: $0).deletingLastPathComponent()) } }
    XCTAssertEqual(got.paths.map { ($0 as NSString).lastPathComponent }, ["1.png", "3.jpg", "5.mp4"])
    XCTAssertEqual([got.failed, got.tooBig], [2, 1])
    guard let first = got.paths.first else { return }
    XCTAssertEqual(try String(contentsOfFile: first, encoding: .utf8), "one")
    XCTAssertEqual(Set(got.paths.map { ($0 as NSString).deletingLastPathComponent }).count, 3, "each alone")
  }

}
