import AVFoundation

/// What the microphone's tap does with each buffer (voice ready design §6; gui/macos/Runner/SpeechPlugin.swift). While a recording is live, it goes
/// to that recording's feed. Between recordings, while the microphone stays on, only the last `keep` seconds are
/// kept, in memory, for the next recording to start with. The tap calls `take` on the audio thread; the rest
/// runs on the main thread.
public final class MicTap {
  public typealias Feed = (AVAudioPCMBuffer) -> Void

  private let keep: TimeInterval
  private let lock = NSLock()
  private var feed: Feed?
  private var ring: [AVAudioPCMBuffer] = []
  private var frames: AVAudioFrameCount = 0

  public init(keep: TimeInterval) { self.keep = keep }

  /// A recording is taking the audio.
  public var attached: Bool {
    lock.lock()
    defer { lock.unlock() }
    return feed != nil
  }

  /// The audio thread's buffer: the feed to hand it to, or nil when it was kept for the next recording.
  public func take(_ buffer: AVAudioPCMBuffer) -> Feed? {
    lock.lock()
    defer { lock.unlock() }
    if let feed { return feed }
    guard let copy = Self.copy(buffer) else { return nil }
    ring.append(copy)
    frames += copy.frameLength
    let limit = AVAudioFrameCount(keep * buffer.format.sampleRate)
    while let first = ring.first, frames - first.frameLength >= limit {
      ring.removeFirst()
      frames -= first.frameLength
    }
    return nil
  }

  /// A recording starts: `feed` gets what was kept, then every buffer, in order and with nothing lost. The
  /// seconds it got from before.
  @discardableResult
  public func attach(_ feed: @escaping Feed) -> TimeInterval {
    lock.lock()
    defer { lock.unlock() }
    var seconds: TimeInterval = 0
    for buffer in ring {
      feed(buffer)
      seconds += Double(buffer.frameLength) / buffer.format.sampleRate
    }
    ring = []
    frames = 0
    self.feed = feed
    return seconds
  }

  /// The recording wants no more audio. Whether one was attached.
  @discardableResult
  public func detach() -> Bool {
    lock.lock()
    defer { lock.unlock() }
    let was = feed != nil
    feed = nil
    return was
  }

  /// The microphone is off: nothing attached, nothing kept.
  public func clear() {
    lock.lock()
    defer { lock.unlock() }
    feed = nil
    ring = []
    frames = 0
  }

  /// `format` with its first channel only, as `first` makes it.
  public static func mono(_ format: AVAudioFormat) -> AVAudioFormat? {
    AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: format.sampleRate, channels: 1, interleaved: false)
  }

  /// The first channel of a float `buffer`, copied into `format` (from `mono`): with voice processing that is the
  /// processed voice, and the others are not for listening to.
  public static func first(_ buffer: AVAudioPCMBuffer, as format: AVAudioFormat) -> AVAudioPCMBuffer? {
    guard buffer.frameLength > 0, let from = buffer.floatChannelData?[0],
          let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: buffer.frameLength),
          let to = out.floatChannelData?[0] else { return nil }
    out.frameLength = buffer.frameLength
    let step = buffer.stride
    for i in 0..<Int(buffer.frameLength) { to[i] = from[i * step] }
    return out
  }

  /// A copy of `buffer`: the tap's own may be reused once its block returns.
  public static func copy(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
    guard buffer.frameLength > 0,
          let out = AVAudioPCMBuffer(pcmFormat: buffer.format, frameCapacity: buffer.frameLength) else { return nil }
    out.frameLength = buffer.frameLength
    let from = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: buffer.audioBufferList))
    let to = UnsafeMutableAudioBufferListPointer(out.mutableAudioBufferList)
    for (a, b) in zip(from, to) {
      guard let src = a.mData, let dst = b.mData else { continue }
      memcpy(dst, src, Int(min(a.mDataByteSize, b.mDataByteSize)))
    }
    return out
  }
}
