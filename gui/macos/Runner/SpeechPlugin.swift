import AVFoundation
import RappSession
#if os(iOS)
import Flutter
import UIKit
#else
import AppKit
import FlutterMacOS
#endif

/// The `rapp/speech` channel: hold-to-talk speech recognition for the voice button.
/// Dart calls `engine` {local_dir} (replies {name, final_wait_ms, denied, unavailable}: the compiled-in engine,
/// how long Dart waits for a final, and the hints for those two starts), `start` (replies `ok` / `asked` /
/// `denied` / `unavailable` / `preparing`, or `cancelled` when a cancel, another start or an interruption overtook
/// it while it set up), `stop` and `cancel`; this side sends `partial` / `final` {text} and `error` {code},
/// `timing` {first_partial_ms, final_ms} (milliseconds, or null) just before each `final`, and `log` {line}.
/// 全局设置's 「语音识别」 row calls `status` (the engine's map and `mic_mode`) and `download`; this side sends
/// `status` {map} whenever it changes. Its 麦克风模式 calls `mic_mode` (replies `ok` / `asked` / `denied` /
/// `unavailable`), which opens the system's microphone modes: only the user can pick 语音突显 there.
/// Everything runs on the main thread except the microphone: turning it on and off takes 100-300 ms, so that has a
/// queue of its own (`audio`), and its buffers go to the recogniser on another (`buffers`). A start replies `ok`
/// before the microphone is on: the first `level` says that it is, and `error` `mic` that it did not come on. On iOS
/// this plugin owns the app's AVAudioSession; macOS has no shared session, so it only owns its audio engine.
/// The recogniser is the `SpeechEngine` compiled in (SpeechEngine.swift); this file knows none by name.
final class SpeechPlugin: NSObject, FlutterPlugin {
  private let channel: FlutterMethodChannel
  private let recognizer: SpeechEngine
  /// The recording in progress: live, or stopped and waiting for its final text. Engines set it once they record.
  var run: SpeechRun?
  /// Bumped by every start, stop, cancel and interruption, so a start still awaiting its setup knows it was overtaken.
  private(set) var generation = 0
  /// The microphone was asked to be on, and not yet to be off (main thread).
  private var micOn = false
  /// Turns the microphone on and off, in the order it was asked to. Owns the five below.
  private let audio = DispatchQueue(label: "rapp.speech.audio", qos: .userInteractive)
  /// Takes the microphone's buffers off its realtime thread.
  private let buffers = DispatchQueue(label: "rapp.speech.buffers", qos: .userInteractive)
  private var engine: AVAudioEngine?
  private var sessionActive = false
  /// The microphone's format while `engine` runs.
  private var micFormat: AVAudioFormat?
  /// `engine` runs with the system's voice processing, which 语音突显 needs (voice isolation design).
  private var processed = false
  /// Another app was playing when the microphone went on: it waits until the microphone is off again (iOS).
  private var othersWait = false
  /// Where the tap's buffers go: the live recording, or the pre-roll while the microphone waits (design §6).
  private let tap = MicTap(keep: SpeechPlugin.preRoll)
  /// Turns the waiting microphone off.
  private var cool: DispatchWorkItem?
  /// Runs while the system's microphone modes are open: the microphone is on only so that they can be picked.
  private var choosing: Timer?
  /// The recording now was asked for by another program (`rapp voice`, rapp-voice spec §5): the window leaving the front
  /// does not end it. Cleared when it ends.
  private var background = false

  /// How long the microphone stays on after a recording no longer needs it, so that the next press records at
  /// once (voice ready design §6), and how much of the audio from just before that press it gets.
  /// On an iPhone or iPad it stays longer, as the next press often follows a look at the answer (fast microphone,
  /// design §7), unless another app's music is waiting for it to go off.
  static let warmFor: TimeInterval = 10
  #if os(iOS)
  static let warmLong: TimeInterval = 60
  #else
  static let warmLong = warmFor
  #endif
  static let preRoll: TimeInterval = 0.3
  /// The longest the microphone stays on for the system's microphone modes.
  static let chooseFor: TimeInterval = 30

  init(channel: FlutterMethodChannel) {
    self.channel = channel
    recognizer = makeSpeechEngine()
    super.init()
    recognizer.plugin = self
    #if os(iOS)
    NotificationCenter.default.addObserver(
      self, selector: #selector(audioInterrupted(_:)),
      name: AVAudioSession.interruptionNotification, object: nil)
    NotificationCenter.default.addObserver(
      self, selector: #selector(resignActive),
      name: UIApplication.willResignActiveNotification, object: nil)
    NotificationCenter.default.addObserver(
      self, selector: #selector(chosen),
      name: UIApplication.didBecomeActiveNotification, object: nil)
    NotificationCenter.default.addObserver(
      self, selector: #selector(chosen),
      name: UIApplication.didEnterBackgroundNotification, object: nil)
    #endif
  }

  #if os(macOS)
  /// The app's main window: losing key status interrupts a live recording.
  private var keyObserver: NSObjectProtocol?
  /// It is key again: the system's microphone modes, if they were open, are closed.
  private var keyBackObserver: NSObjectProtocol?

  /// macOS entry point: also watches `window` so that it resigning key ends a live recording.
  static func register(with registrar: FlutterPluginRegistrar, window: NSWindow) {
    let plugin = makePlugin(registrar)
    plugin.keyObserver = NotificationCenter.default.addObserver(
      forName: NSWindow.didResignKeyNotification, object: window, queue: .main
    ) { [weak plugin] _ in
      guard let plugin, plugin.choosing == nil else { return }  // The microphone modes just opened.
      guard !plugin.background else { return }  // Another program records; rApp's window is not where it is held.
      plugin.interrupt()
    }
    plugin.keyBackObserver = NotificationCenter.default.addObserver(
      forName: NSWindow.didBecomeKeyNotification, object: window, queue: .main
    ) { [weak plugin] _ in plugin?.chosen() }
  }
  #endif

  static func register(with registrar: FlutterPluginRegistrar) {
    _ = makePlugin(registrar)
  }

  @discardableResult
  private static func makePlugin(_ registrar: FlutterPluginRegistrar) -> SpeechPlugin {
    #if os(iOS)
    let messenger = registrar.messenger()
    #else
    let messenger = registrar.messenger
    #endif
    let channel = FlutterMethodChannel(name: "rapp/speech", binaryMessenger: messenger)
    let plugin = SpeechPlugin(channel: channel)
    registrar.addMethodCallDelegate(plugin, channel: channel)
    return plugin
  }

  func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    switch call.method {
    case "engine":
      recognizer.prepare(localDir: (call.arguments as? [String: Any])?["local_dir"] as? String)
      result([
        "name": recognizer.name,
        "final_wait_ms": Int((recognizer.dartWait * 1000).rounded()),
        "denied": recognizer.deniedText,
        "unavailable": recognizer.unavailableText,
      ])
    case "status":
      result(status())
    case "mic_mode":
      chooseMicMode(result)
    case "download":
      recognizer.downloadModel()
      result(nil)
    case "delete":
      recognizer.deleteModel()
      result(nil)
    case "start":
      // Words to expect (the gateway's hotwords): names and products said often and heard wrong.
      let args = call.arguments as? [String: Any]
      let words = (args?["hotwords"] as? [String])?.filter { !$0.isEmpty } ?? []
      start(result, hotwords: Array(words.prefix(100)), background: args?["background"] as? Bool == true)
    case "stop":
      stop()
      result(nil)
    case "cancel":
      generation += 1
      end()
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  // MARK: - Start, stop, end

  private func start(_ result: @escaping FlutterResult, hotwords: [String], background: Bool = false) {
    let pressedAt = Self.now()
    generation += 1
    let gen = generation
    end()  // A second start cancels the first, silently: Dart has already moved on.
    self.background = background
    chosen()
    recognizer.pressed()
    switch access() {
    case .denied:
      return result("denied")
    case .ask:
      askAccess()
      return result("asked")  // This hold does not record.
    case .granted:
      break
    }
    recognizer.start(gen, hotwords: hotwords, pressedAt: pressedAt, reply: result)
  }

  /// Ends the audio; the recogniser delivers its final text, or `finalGrace` later this side sends what it has.
  private func stop() {
    guard let run, !run.stopped else {
      generation += 1  // Nothing live: just make sure a start still setting up does not begin recording.
      return
    }
    run.stopped = true
    run.stoppedAt = Self.now()
    park()
    run.finish()
    let grace = recognizer.finalGrace
    DispatchQueue.main.asyncAfter(deadline: .now() + grace) { [weak self, weak run] in
      guard let self, let run else { return }
      if run === self.run {
        self.log("voice: no final \(Int((grace * 1000).rounded()))ms after release, sent the last partial")
      }
      self.final(run, run.text)
    }
  }

  /// Drops the current recording, if any, without telling Dart. The microphone waits for the next press.
  private func end() {
    background = false
    guard let run else { return }
    self.run = nil
    run.abort()
    park()
  }

  // MARK: - Events to Dart (main thread; events from a recording that is no longer current are dropped)

  func partial(_ run: SpeechRun, _ text: String) {
    guard run === self.run else { return }
    run.text = text
    if run.firstPartialAt == nil, !text.isEmpty { run.firstPartialAt = Self.now() }
    channel.invokeMethod("partial", arguments: ["text": text])
  }

  func final(_ run: SpeechRun, _ text: String) {
    guard run === self.run else { return }
    let at = Self.now()
    end()
    channel.invokeMethod("timing", arguments: [
      "first_partial_ms": Self.ms(from: run.startedAt, to: run.firstPartialAt),
      "final_ms": Self.ms(from: run.stoppedAt, to: at),
    ])
    channel.invokeMethod("final", arguments: ["text": text])
  }

  /// The engine's status changed: 「语音识别」 follows it.
  func statusChanged() {
    channel.invokeMethod("status", arguments: status())
  }

  private func status() -> [String: Any] {
    recognizer.status().merging(["mic_mode": Self.micMode(AVCaptureDevice.preferredMicrophoneMode)]) { own, _ in own }
  }

  private static func micMode(_ mode: AVCaptureDevice.MicrophoneMode) -> String {
    switch mode {
    case .voiceIsolation: return "isolation"
    case .wideSpectrum: return "wide"
    default: return "standard"
    }
  }

  // MARK: - 麦克风模式

  /// Opens the system's microphone modes. They are offered only while the app records with voice processing, so
  /// the microphone goes on for it, and what it hears is dropped.
  private func chooseMicMode(_ result: @escaping FlutterResult) {
    generation += 1
    let gen = generation
    end()
    chosen()
    switch access() {
    case .denied:
      return result("denied")
    case .ask:
      askAccess()
      return result("asked")
    case .granted:
      break
    }
    stopAudio()
    micOn = true
    audio.async { [weak self] in
      let ok = self?.openMic(processed: true) ?? false
      DispatchQueue.main.async {
        guard let self, gen == self.generation else { return result("ok") }  // A press or leaving the app came first.
        guard ok else {
          self.stopAudio()
          return result("unavailable")
        }
        self.showMicModes()
        result("ok")
      }
    }
  }

  private func showMicModes() {
    var seen = AVCaptureDevice.preferredMicrophoneMode
    let until = Date().addingTimeInterval(Self.chooseFor)
    choosing = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
      guard let self else { return }
      let mode = AVCaptureDevice.preferredMicrophoneMode
      if mode != seen {
        seen = mode
        self.statusChanged()
      }
      if Date() >= until { self.chosen() }
    }
    AVCaptureDevice.showSystemUserInterface(.microphoneModes)
  }

  /// The system's microphone modes are closed, or have had long enough: the microphone goes off.
  @objc private func chosen() {
    guard let choosing else { return }
    choosing.invalidate()
    self.choosing = nil
    stopAudio()
    log("voice: microphone mode \(Self.micMode(AVCaptureDevice.preferredMicrophoneMode))")
    statusChanged()
  }

  /// A line for the app's log.
  func log(_ line: String) {
    channel.invokeMethod("log", arguments: ["line": line])
  }

  /// Monotonic seconds, for the timing event.
  private static func now() -> TimeInterval { ProcessInfo.processInfo.systemUptime }

  /// Whole milliseconds from `start` to `end`, or NSNull (null in Dart) when either is missing.
  private static func ms(from start: TimeInterval?, to end: TimeInterval?) -> Any {
    guard let start, let end else { return NSNull() }
    return max(0, Int(((end - start) * 1000).rounded()))
  }

  /// A recogniser error. After `stop` it only means no more text is coming (for example, no speech).
  func failed(_ run: SpeechRun) {
    guard run === self.run else { return }
    if run.stopped { return final(run, run.text) }
    end()
    channel.invokeMethod("error", arguments: ["code": "failed"])
  }

  /// The microphone did not come on for `run`.
  private func micFailed(_ run: SpeechRun) {
    guard run === self.run else { return }
    let stopped = run.stopped
    if stopped { final(run, run.text) } else { end() }
    stopAudio()
    if !stopped { channel.invokeMethod("error", arguments: ["code": "mic"]) }
  }

  // MARK: - Interruptions

  #if os(iOS)
  @objc private func audioInterrupted(_ note: Notification) {
    guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
          AVAudioSession.InterruptionType(rawValue: raw) == .began else { return }
    DispatchQueue.main.async { [weak self] in self?.interrupt() }
  }

  @objc private func resignActive() {
    DispatchQueue.main.async { [weak self] in
      guard let self, self.choosing == nil else { return }  // The microphone modes just opened over the app.
      self.interrupt()
    }
  }

  #endif

  /// A call, Siri, Control Center or leaving the app: a live recording is cancelled and Dart told so.
  /// A stopped one is only waiting for its text and keeps going. Either way the microphone goes off now.
  private func interrupt() {
    chosen()
    generation += 1
    if let run, !run.stopped {
      end()
      channel.invokeMethod("error", arguments: ["code": "interrupted"])
    }
    if micOn { log("voice: microphone off (interrupted)") }
    stopAudio()
  }

  // MARK: - Permissions: the microphone here, the rest the engine's

  private func access() -> SpeechAccess {
    let own = recognizer.access()
    #if os(iOS)
    let mic = AVAudioApplication.shared.recordPermission
    let micDenied = mic == .denied
    let micUndecided = mic == .undetermined
    #else
    let mic = AVCaptureDevice.authorizationStatus(for: .audio)
    let micDenied = mic == .denied || mic == .restricted
    let micUndecided = mic == .notDetermined
    #endif
    if own == .denied || micDenied { return .denied }
    if own == .ask || micUndecided { return .ask }
    return .granted
  }

  /// Asks for whatever is not yet decided: the engine's own permissions first, then the microphone.
  private func askAccess() {
    let askMic = {
      #if os(iOS)
      if AVAudioApplication.shared.recordPermission == .undetermined {
        AVAudioApplication.requestRecordPermission { _ in }
      }
      #else
      if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
        AVCaptureDevice.requestAccess(for: .audio) { _ in }
      }
      #endif
    }
    recognizer.askAccess(then: askMic)
  }

  // MARK: - Audio

  /// Gives `run` (already `self.run`) the microphone: the one still on from the last recording (design §6), or a
  /// fresh one. Returns at once. `makeFeed` gets the microphone's format and returns what each buffer is handed to,
  /// or nil to give up; both are called off the main thread, the buffers one at a time and in order.
  func startAudio(_ run: SpeechRun, _ makeFeed: @escaping (AVAudioFormat) -> ((AVAudioPCMBuffer) -> Void)?) {
    cool?.cancel()
    cool = nil
    micOn = true
    // Only what the user picked costs its slower start: without 语音突显 the microphone is as it always was.
    let isolate = AVCaptureDevice.preferredMicrophoneMode == .voiceIsolation
    let claim = tap.claim()
    audio.async { [weak self] in
      guard let self else { return }
      let warm = self.engine?.isRunning == true && self.processed == isolate
      if !warm {
        self.closeMic()  // Off, or stopped under us (another input device, the system): start it afresh.
        if !isolate || !self.openMic(processed: true) { _ = self.openMic(processed: false) }
      }
      guard let format = self.micFormat, let feed = makeFeed(format) else {
        DispatchQueue.main.async { self.micFailed(run) }
        return
      }
      let how = (warm ? "already on" : "on") + (self.processed ? " with voice isolation" : isolate ? ", no voice isolation" : "")
      // Dart's 「正在听…」 waits for the first level; the rest are a tenth of a second apart.
      let meter = LevelMeter(every: 0.1)
      var first = true
      self.tap.attach({ [weak self] buffer in
        feed(buffer)
        if first {
          first = false
          let ms = Int(((Self.now() - run.startedAt) * 1000).rounded())
          DispatchQueue.main.async { self?.log("voice: microphone \(how), first audio \(ms)ms after the press") }
        }
        guard let rms = meter.add(buffer) else { return }
        let value = Self.level(rms: rms)
        DispatchQueue.main.async {
          guard let self, run === self.run, !run.stopped else { return }
          self.channel.invokeMethod("level", arguments: ["value": value])
        }
      }, for: claim)
    }
  }

  /// Turns the microphone on, with the system's voice processing or as raw as it comes (`audio` queue). What it
  /// hears goes to `tap`.
  private func openMic(processed: Bool) -> Bool {
    func fail(_ why: String) -> Bool {
      DispatchQueue.main.async { self.log("voice: \(why)") }
      closeMic()
      return false
    }
    #if os(iOS)
    let session = AVAudioSession.sharedInstance()
    othersWait = session.isOtherAudioPlaying
    do {
      // Voice processing is an input and an output in one, so it needs a category with both.
      if processed {
        try session.setCategory(.playAndRecord, mode: .default, options: [])
      } else {
        try session.setCategory(.record, mode: .measurement, options: [])
      }
      // Else iOS mutes haptics while recording: the press and each pick change are felt (spec §5.1).
      try session.setAllowHapticsAndSystemSoundsDuringRecording(true)
      // Small hardware buffers (~20 ms): audio reaches the recogniser sooner. A hint; iOS may round it.
      try? session.setPreferredIOBufferDuration(0.02)
      try session.setActive(true)
    } catch {
      return fail("no audio session: \(error.localizedDescription)")
    }
    #endif
    sessionActive = true
    let engine = AVAudioEngine()
    self.engine = engine
    let input = engine.inputNode
    if processed {
      do {
        try input.setVoiceProcessingEnabled(true)
      } catch {
        return fail("voice processing failed: \(error.localizedDescription)")
      }
      // Whatever else is playing keeps its volume, as far as the system allows.
      input.voiceProcessingOtherAudioDuckingConfiguration = .init(enableAdvancedDucking: false, duckingLevel: .min)
    }
    let native = input.outputFormat(forBus: 0)
    guard native.sampleRate > 0, native.channelCount > 0, let format = MicTap.mono(native) else {
      return fail("no microphone")
    }
    // A sink, not a tap on the input: a tap saves up 100 ms before it hands over anything. Its block is on the
    // realtime thread, so it only copies (with voice processing a Mac gives nine channels: the first is the voice).
    let tap = self.tap
    let buffers = self.buffers
    let sink = AVAudioSinkNode { _, frames, list in
      if let buffer = MicTap.first(list, frames: frames, as: format) {
        buffers.async { tap.take(buffer)?(buffer) }
      }
      return noErr
    }
    engine.attach(sink)
    engine.connect(input, to: sink, format: native)
    engine.prepare()
    do {
      try engine.start()
    } catch {
      return fail("microphone did not start: \(error.localizedDescription)")
    }
    micFormat = format
    self.processed = processed
    return true
  }

  /// The recording no longer takes the audio: the microphone stays on a while, keeping only the pre-roll, then goes
  /// off unless a press took it (design §6). One let go before the microphone was on leaves it coming on.
  private func park() {
    guard tap.detach(), micOn else { return }
    cool?.cancel()
    let item = DispatchWorkItem {}
    cool = item
    audio.async { [weak self] in
      guard let self else { return }
      let wait = self.othersWait ? Self.warmFor : Self.warmLong
      let processed = self.processed
      DispatchQueue.main.async {
        // What the system really did: the microphone in use may not support the mode the user picked.
        if processed {
          self.log("voice: recorded with microphone mode \(Self.micMode(AVCaptureDevice.activeMicrophoneMode))")
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + wait) {
          guard !item.isCancelled else { return }
          self.stopAudio()
          self.log("voice: microphone off after \(Int(wait))s unused")
        }
      }
    }
  }

  /// Microphone loudness 0...1: decibels of `rms`, -50 dB (or less) = 0, 0 dB = 1.
  static func level(rms: Float) -> Double {
    let db = 20 * log10(Double(max(rms, 1e-7)))
    return min(max((db + 50) / 50, 0), 1)
  }

  /// Turns the microphone off, after whatever it was asked before.
  private func stopAudio() {
    cool?.cancel()
    cool = nil
    guard micOn else { return }
    micOn = false
    audio.async { [weak self] in self?.closeMic() }
  }

  /// `audio` queue.
  private func closeMic() {
    engine?.stop()
    engine = nil
    micFormat = nil
    processed = false
    buffers.sync {}  // The last buffers are in: the next microphone's may have another format.
    tap.clear()
    if sessionActive {
      sessionActive = false
      #if os(iOS)
      try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
      #endif
    }
  }
}
