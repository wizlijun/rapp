import AVFoundation

/// What the microphone's tap does with each buffer (voice ready design §6; gui/macos/Runner/SpeechPlugin.swift). While a recording is live, it goes
/// to that recording's feed. Between recordings, while the microphone stays on, only the last `keep` seconds are
/// kept, in memory, for the next recording to start with. A press claims the audio at once (`claim`), and gets it
/// once the microphone is on (`attach`), unless it was let go in between (`detach`). Any thread.
public final class MicTap {
  public typealias Feed = (AVAudioPCMBuffer) -> Void

  private let keep: TimeInterval
  private let lock = NSLock()
  private var feed: Feed?
  private var ring: [AVAudioPCMBuffer] = []
  private var frames: AVAudioFrameCount = 0
  /// The recording that may attach, until it is detached.
  private var claimed: Int?
  private var claims = 0

  public init(keep: TimeInterval) { self.keep = keep }

  /// A recording is taking the audio.
  public var attached: Bool {
    lock.lock()
    defer { lock.unlock() }
    return feed != nil
  }

  /// A recording wants the audio: the number to `attach` it with. Takes it from any other.
  public func claim() -> Int {
    lock.lock()
    defer { lock.unlock() }
    feed = nil
    claims += 1
    claimed = claims
    return claims
  }

  /// The microphone's next buffer: the feed to hand it to, or nil when it was kept for the next recording.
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

  /// The microphone is on: `feed` gets what was kept, then every buffer, in order and with nothing lost. The
  /// seconds it got from before; nil when the recording no longer wants them.
  @discardableResult
  public func attach(_ feed: @escaping Feed, for claim: Int) -> TimeInterval? {
    lock.lock()
    defer { lock.unlock() }
    guard claim == claimed else { return nil }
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

  /// The recording wants no more audio. Whether one was attached, or waiting to be.
  @discardableResult
  public func detach() -> Bool {
    lock.lock()
    defer { lock.unlock() }
    let was = claimed != nil
    claimed = nil
    feed = nil
    return was
  }

  /// The microphone is off: nothing attached, nothing kept. A recording still waiting for it keeps its claim.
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

  /// The first channel of `frames` float samples, copied into `format` (from `mono`): with voice processing that is
  /// the processed voice, and the others are not for listening to.
  public static func first(
    _ list: UnsafePointer<AudioBufferList>, frames: AVAudioFrameCount, as format: AVAudioFormat
  ) -> AVAudioPCMBuffer? {
    let from = list.pointee.mBuffers
    let step = Int(max(from.mNumberChannels, 1))
    guard frames > 0, let data = from.mData,
          Int(from.mDataByteSize) >= Int(frames) * step * MemoryLayout<Float>.size,
          let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames),
          let to = out.floatChannelData?[0] else { return nil }
    out.frameLength = frames
    let samples = data.assumingMemoryBound(to: Float.self)
    for i in 0..<Int(frames) { to[i] = samples[i * step] }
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

/// One recording's loudness: the RMS of its first buffer at once, as that says the microphone is on, then one for
/// every `every` seconds of audio, however small the buffers are.
public final class LevelMeter {
  private let every: TimeInterval
  private var sum: Float = 0
  private var count = 0
  private var started = false

  public init(every: TimeInterval) { self.every = every }

  /// The RMS when one is due, else nil.
  public func add(_ buffer: AVAudioPCMBuffer) -> Float? {
    guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return nil }
    for i in 0..<Int(buffer.frameLength) { sum += samples[i] * samples[i] }
    count += Int(buffer.frameLength)
    guard !started || Double(count) >= every * buffer.format.sampleRate else { return nil }
    started = true
    defer {
      sum = 0
      count = 0
    }
    return (sum / Float(count)).squareRoot()
  }
}
