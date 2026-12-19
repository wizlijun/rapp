#if RAPP_SPEECH_XASR
import AVFoundation

/// The X-ASR offline model through rust/speech-xasr (X-ASR design 2026-12-08), used by SpeechEngineAuto once the
/// user has downloaded it. The microphone is converted to 16 kHz mono 16-bit and handed to one serial queue, which
/// pushes it, asks for partials after each push and decodes the final; nothing is recognised on the audio thread.
/// The model lives in `<data root>/local/x-asr` on this machine only; SpeechEngineAuto says when to load it
/// (`load`). Hotwords are taken and not used: the model was not trained for them.
final class SpeechEngineXasr: SpeechEngine {
  weak var plugin: SpeechPlugin?
  let name = "xasr"
  /// The final can take longer than the system's, more so on a phone (design §5.4).
  let finalGrace: TimeInterval = 5
  let dartWait: TimeInterval = 5.1
  var deniedText: String { RunnerWords.text("speech.xasr.denied") }
  var unavailableText: String { RunnerWords.text("speech.xasr.unavailable") }

  /// Everything that touches the library: loading, pushing, partials, finals and frees, in order.
  private let queue = DispatchQueue(label: "rapp.speech.xasr", qos: .userInitiated)
  /// The model directory, once Dart has said where the data lives.
  private var dir: String?
  private var model: OpaquePointer?
  /// Starts waiting for a load under way (main thread); nil = no load running.
  private var waiting: [(OpaquePointer?) -> Void]?

  var isLoaded: Bool { model != nil }
  var isLoading: Bool { waiting != nil }
  /// Main thread, after each load: whether it worked.
  var loadEnded: (Bool) -> Void = { _ in }

  /// Only says where the model is: SpeechEngineAuto decides when it is read.
  func prepare(localDir: String?) {
    guard let localDir, dir == nil else { return }
    dir = (localDir as NSString).appendingPathComponent("x-asr")
  }

  /// Reads the model in the background unless it is loaded or loading.
  func load() { withModel { _ in } }

  /// Lets go of the model and deletes its files; a recording under way keeps its own reference. Not while loading.
  func unload() {
    guard !isLoading, let dir else { return }
    let old = model
    model = nil
    queue.async { xasr_model_free(old) }
    try? FileManager.default.removeItem(atPath: dir)
  }

  /// The microphone is the plugin's; this engine needs nothing else.
  func access() -> SpeechAccess { .granted }
  func askAccess(then: @escaping () -> Void) { then() }

  func start(_ gen: Int, hotwords: [String], pressedAt: TimeInterval, reply result: @escaping (String) -> Void) {
    withModel { [weak self] model in
      guard let self, let model else { return result("unavailable") }
      guard gen == self.plugin?.generation else { return result("cancelled") }
      result(self.record(model, pressedAt: pressedAt))
    }
  }

  /// Calls `use` on the main thread with the model, loading it first if needed; nil when there is none. Files
  /// that are there and do not load never will: they are deleted, and 重试 downloads them again (as on Android).
  private func withModel(_ use: @escaping (OpaquePointer?) -> Void) {
    if let model { return use(model) }
    if waiting != nil {
      waiting?.append(use)
      return
    }
    guard let dir else { return use(nil) }
    waiting = [use]
    queue.async { [weak self] in
      let t0 = ProcessInfo.processInfo.systemUptime
      var err: UnsafeMutablePointer<CChar>?
      let loaded = xasr_load(dir, &err)
      let ms = Int(((ProcessInfo.processInfo.systemUptime - t0) * 1000).rounded())
      let why = err.map { String(cString: $0) } ?? ""
      xasr_string_free(err)
      let dropped = loaded == nil && FileManager.default.fileExists(atPath: dir)
      if dropped { try? FileManager.default.removeItem(atPath: dir) }
      DispatchQueue.main.async {
        guard let self else { return xasr_model_free(loaded) }
        if let loaded {
          self.model = loaded
          self.plugin?.log("voice xasr: model loaded in \(ms)ms from \(dir)")
        } else {
          self.plugin?.log("voice xasr: no model in \(dir) (\(ms)ms): \(why)\(dropped ? "; files deleted" : "")")
        }
        let waiters = self.waiting ?? []
        self.waiting = nil
        self.loadEnded(loaded != nil)
        for use in waiters { use(loaded) }
      }
    }
  }

  /// Starts the microphone into a new recording; `start`'s reply.
  private func record(_ model: OpaquePointer, pressedAt: TimeInterval) -> String {
    guard let target = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000, channels: 1, interleaved: true),
          let handle = xasr_stream_new(model) else { return "unavailable" }
    let stream = XasrRecording(handle)
    let run = SpeechRun(startedAt: pressedAt)
    let queue = self.queue
    run.recognizer = stream
    let feed = { [weak self, weak run] (mic: AVAudioFormat) -> ((AVAudioPCMBuffer) -> Void)? in
      guard let converter = AVAudioConverter(from: mic, to: target) else { return nil }
      return { [weak self, weak run] buffer in
        guard let out = SpeechAudio.convert(buffer, with: converter), let samples = out.int16ChannelData?[0] else {
          return
        }
        let pcm = Array(UnsafeBufferPointer(start: samples, count: Int(out.frameLength)))
        queue.async {
          guard let handle = stream.handle else { return }
          stream.samples += pcm.count
          guard pcm.withUnsafeBufferPointer({ xasr_push(handle, $0.baseAddress, $0.count) }) else {
            stream.free()
            DispatchQueue.main.async {
              guard let self, let run else { return }
              self.plugin?.log("voice xasr: decoding failed")
              self.plugin?.failed(run)
            }
            return
          }
          guard let text = Self.take(xasr_partial(handle)) else { return }
          DispatchQueue.main.async {
            guard let self, let run else { return }
            self.plugin?.partial(run, text)
          }
        }
      }
    }
    run.finish = { [weak self, weak run] in
      queue.async {
        guard let handle = stream.handle else { return }
        stream.handle = nil
        let seconds = Double(stream.samples) / 16000
        let t0 = ProcessInfo.processInfo.systemUptime
        let text = Self.take(xasr_finish(handle))
        let ms = Int(((ProcessInfo.processInfo.systemUptime - t0) * 1000).rounded())
        DispatchQueue.main.async {
          guard let self, let run, let plugin = self.plugin else { return }
          plugin.log(String(format: "voice xasr: %.1fs of audio, final decoded in %dms", seconds, ms))
          if let text { plugin.final(run, text) } else { plugin.failed(run) }
        }
      }
    }
    run.abort = { queue.async { stream.free() } }
    plugin?.run = run
    plugin?.startAudio(run, feed)
    return "ok"
  }

  /// The library's string as a Swift one, freeing it; nil for NULL.
  static func take(_ s: UnsafeMutablePointer<CChar>?) -> String? {
    guard let s else { return nil }
    defer { xasr_string_free(s) }
    return String(cString: s)
  }
}

/// One recording's library handle; touched on the engine's queue only. Nil once finished or freed.
private final class XasrRecording {
  var handle: OpaquePointer?
  /// 16 kHz samples pushed so far, for the log.
  var samples = 0
  init(_ handle: OpaquePointer) { self.handle = handle }

  func free() {
    guard let handle else { return }
    self.handle = nil
    xasr_stream_free(handle)
  }
}
#endif
