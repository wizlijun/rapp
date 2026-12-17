// Standalone regression probe for the reopen fix (SF-261217-02): compiles production code without Flutter.
//   swiftc -parse-as-library gui/macos/Runner/AppReopen.swift gui/macos/RunnerTests/app-reopen-probe.swift \
//     -o /tmp/rapp-app-reopen-probe && /tmp/rapp-app-reopen-probe
// It locks files in a temporary directory of its own, never rApp's lock files.
import Foundation

private var failures = 0

private func check(_ okay: Bool, _ what: String) {
  if okay {
    print("ok   \(what)")
  } else {
    print("FAIL \(what)")
    failures += 1
  }
}

@main
struct AppReopenProbe {
  static func main() {
    let args = CommandLine.arguments
    // Child mode: hold the lock like a main process until stdin closes.
    if args.count == 3 && args[1] == "hold" {
      guard let fd = GuiLock.claim(at: args[2]), fd >= 0 else { exit(3) }
      print("held"); fflush(stdout)
      _ = FileHandle.standardInput.readDataToEndOfFile()
      exit(0)
    }
    policy()
    locks(selfPath: args[0])
    if failures > 0 {
      print("FAIL: \(failures) app-reopen-probe check(s) failed")
      exit(1)
    }
    print("OK: all app-reopen-probe checks passed")
  }

  static func policy() {
    typealias P = ReopenPolicy
    check(P.action(isConnectionManager: false, mainRunning: true, sinceLaunch: nil) == .showOwnWindow,
          "main process: its own main window")
    check(P.action(isConnectionManager: false, mainRunning: false, sinceLaunch: 1) == .showOwnWindow,
          "main process: never starts another")
    check(P.action(isConnectionManager: true, mainRunning: true, sinceLaunch: nil) == .showRunningMain,
          "--cm, main running: hand off to it")
    check(P.action(isConnectionManager: true, mainRunning: true, sinceLaunch: 1) == .showRunningMain,
          "--cm, main it started is up: hand off to it")
    check(P.action(isConnectionManager: true, mainRunning: false, sinceLaunch: nil) == .launchMain,
          "--cm, no main: start one")
    check(P.action(isConnectionManager: true, mainRunning: false, sinceLaunch: 2) == .wait,
          "--cm, started one 2 s ago that has no lock yet: wait")
    check(P.action(isConnectionManager: true, mainRunning: false, sinceLaunch: P.launchGrace + 1) == .launchMain,
          "--cm, the one it started never came up: start again")
    check(P.action(isConnectionManager: true, mainRunning: false, sinceLaunch: -3) == .launchMain,
          "--cm, clock went back: start one")
  }

  static func locks(selfPath: String) {
    let dir = (NSTemporaryDirectory() as NSString).appendingPathComponent("rapp-app-reopen-probe-\(getpid())")
    try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(atPath: dir) }
    let path = (dir as NSString).appendingPathComponent("gui.lock")

    check(!GuiLock.isHeld(at: path), "no lock file (nothing since boot): main not running")
    check(!FileManager.default.fileExists(atPath: path), "the probe does not create the lock file")

    // In this process: a claimed lock is seen as held through another descriptor.
    guard let fd = GuiLock.claim(at: path), fd >= 0 else { return check(false, "claim a free lock") }
    check(true, "claim a free lock")
    check(GuiLock.isHeld(at: path), "claimed lock: main running")
    check(GuiLock.claim(at: path) == nil, "a second main loses the claim (hands off)")
    let pid = (try? String(contentsOfFile: path, encoding: .utf8)) ?? ""
    check(pid == "\(getpid())", "the lock file names the holder's pid")
    close(fd)
    check(!GuiLock.isHeld(at: path), "holder gone, file left behind: main not running")
    check(!GuiLock.isHeld(at: path), "probing twice leaves it free")
    if let again = GuiLock.claim(at: path), again >= 0 {
      check(true, "after a probe, a main can still claim")
      close(again)
    } else {
      check(false, "after a probe, a main can still claim")
    }

    // Across processes, as with a real main process and a connection manager.
    let child = Process()
    child.executableURL = URL(fileURLWithPath: selfPath)
    child.arguments = ["hold", path]
    let input = Pipe(), output = Pipe()
    child.standardInput = input
    child.standardOutput = output
    do { try child.run() } catch { return check(false, "start the holder process: \(error)") }
    let line = String(data: output.fileHandleForReading.availableData, encoding: .utf8) ?? ""
    check(line.hasPrefix("held"), "another process holds the lock")
    check(GuiLock.isHeld(at: path), "main in another process: running")
    check(GuiLock.claim(at: path) == nil, "main in another process: a new main hands off")
    try? input.fileHandleForWriting.close()
    child.waitUntilExit()
    check(!GuiLock.isHeld(at: path), "the other process quit: main not running")

    // A crash drops the lock too.
    let crash = Process()
    crash.executableURL = URL(fileURLWithPath: selfPath)
    crash.arguments = ["hold", path]
    let crashIn = Pipe(), crashOut = Pipe()
    crash.standardInput = crashIn
    crash.standardOutput = crashOut
    do { try crash.run() } catch { return check(false, "start the crashing holder: \(error)") }
    _ = crashOut.fileHandleForReading.availableData
    check(GuiLock.isHeld(at: path), "before the crash: running")
    kill(crash.processIdentifier, SIGKILL)
    crash.waitUntilExit()
    check(!GuiLock.isHeld(at: path), "holder killed: main not running")
  }
}
