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
