import Foundation

/// The app lock's idle count lives in Dart; input that never reaches Flutter (keys the runner routes itself, a detached
/// window, the native writing panel) is told to it as an `activity` call. It only needs to hear of it now and then:
/// at most once per `every` seconds.
public struct ActivityThrottle {
  public let every: TimeInterval
  private var last: TimeInterval?

  public init(every: TimeInterval = 5) {
    self.every = every
  }

  /// True when a call may go now. `now`: seconds on a monotonic clock (`systemUptime`); one that went back starts over.
  public mutating func pass(at now: TimeInterval) -> Bool {
    if let last, now >= last, now - last < every { return false }
    last = now
    return true
  }
}
