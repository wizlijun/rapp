import AVFoundation
import XCTest
@testable import RappSession

final class MicTapTests: XCTestCase {
  let mono = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 1)!

  func buffer(_ value: Float, frames: AVAudioFrameCount = 1024) -> AVAudioPCMBuffer {
    let b = AVAudioPCMBuffer(pcmFormat: mono, frameCapacity: frames)!
    b.frameLength = frames
    for i in 0..<Int(frames) { b.floatChannelData![0][i] = value }
    return b
  }

  func first(_ b: AVAudioPCMBuffer) -> Float { b.floatChannelData![0][0] }

  func testFirstTakesOnlyTheFirstChannel() {
    for interleaved in [false, true] {
      // Nine channels, as a Mac gives with voice processing; more than two need a layout.
      let layout = AVAudioChannelLayout(layoutTag: kAudioChannelLayoutTag_DiscreteInOrder | 9)!
      let nine = AVAudioFormat(
        commonFormat: .pcmFormatFloat32, sampleRate: 48000, interleaved: interleaved, channelLayout: layout)
      let b = AVAudioPCMBuffer(pcmFormat: nine, frameCapacity: 4)!
      b.frameLength = 4
      for c in 0..<9 { for i in 0..<4 { b.floatChannelData![c][i * b.stride] = Float(c * 10 + i) } }
      let format = MicTap.mono(nine)!
      XCTAssertEqual(format.channelCount, 1)
      XCTAssertEqual(format.sampleRate, 48000)
      let out = MicTap.first(b.audioBufferList, frames: b.frameLength, as: format)!
      XCTAssertEqual((0..<Int(out.frameLength)).map { out.floatChannelData![0][$0] }, [0, 1, 2, 3])
    }
  }

  func testBetweenRecordingsOnlyTheLastStretchIsKept() {
    let tap = MicTap(keep: 0.3)
    XCTAssertFalse(tap.attached)
    for i in 0..<40 { XCTAssertNil(tap.take(buffer(Float(i)))) }
    var got: [Float] = []
    let seconds = tap.attach({ got.append(self.first($0)) }, for: tap.claim())!
    // 0.3 s at 48 kHz is 14400 frames: 15 buffers of 1024 cover it, 14 do not.
    XCTAssertEqual(got, (25..<40).map(Float.init))
    XCTAssertEqual(seconds, 15 * 1024 / 48000, accuracy: 1e-9)
  }

  func testTheRecordingGetsTheKeptAudioThenTheLiveAudio() {
    let tap = MicTap(keep: 0.3)
    _ = tap.take(buffer(1))
    _ = tap.take(buffer(2))
    var got: [Float] = []
    tap.attach({ got.append(self.first($0)) }, for: tap.claim())
    XCTAssertTrue(tap.attached)
    let live = buffer(3)
    guard let feed = tap.take(live) else { return XCTFail("a live buffer goes to the feed") }
    feed(live)
    XCTAssertEqual(got, [1, 2, 3])
    // Taken: the next recording starts with nothing from this one.
    XCTAssertTrue(tap.detach())
    XCTAssertEqual(tap.attach({ _ in }, for: tap.claim()), 0)
  }

  func testDetachSaysWhetherARecordingWasAttached() {
    let tap = MicTap(keep: 0.3)
    XCTAssertFalse(tap.detach())
    tap.attach({ _ in }, for: tap.claim())
    XCTAssertTrue(tap.detach())
    XCTAssertFalse(tap.detach())
    XCTAssertFalse(tap.attached)
  }

  func testAPressLetGoBeforeTheMicrophoneIsOnGetsNothing() {
    let tap = MicTap(keep: 0.3)
    let early = tap.claim()
    XCTAssertFalse(tap.attached)
    XCTAssertTrue(tap.detach(), "it was waiting")
    XCTAssertNil(tap.take(buffer(1)), "the microphone comes on for nobody: kept")
    XCTAssertNil(tap.attach({ _ in XCTFail("let go") }, for: early))
    XCTAssertFalse(tap.attached)
    // The next press has it, and one overtaken by another does not.
    let second = tap.claim()
    let third = tap.claim()
    XCTAssertNil(tap.attach({ _ in XCTFail("overtaken") }, for: second))
    var got: [Float] = []
    XCTAssertNotNil(tap.attach({ got.append(self.first($0)) }, for: third))
    XCTAssertEqual(got, [1])
  }

  func testClearKeepsTheClaimOfAPressWaitingForTheMicrophone() {
    let tap = MicTap(keep: 0.3)
    let claim = tap.claim()
    tap.clear()
    XCTAssertNotNil(tap.attach({ _ in }, for: claim))
  }

  func testLevelComesAtOnceThenEveryTenthOfASecond() {
    let meter = LevelMeter(every: 0.1)
    var at: [Int] = []
    for i in 0..<30 { if let v = meter.add(buffer(0.5, frames: 480)) { at.append(i); XCTAssertEqual(v, 0.5, accuracy: 1e-4) } }
    XCTAssertEqual(at, [0, 10, 20])
  }

  func testClearDropsTheKeptAudioAndTheRecording() {
    let tap = MicTap(keep: 0.3)
    _ = tap.take(buffer(1))
    tap.clear()
    var got: [Float] = []
    XCTAssertEqual(tap.attach({ got.append(self.first($0)) }, for: tap.claim()), 0)
    XCTAssertTrue(got.isEmpty)
    tap.clear()
    XCTAssertFalse(tap.attached)
  }

  func testCopiesAreTheirOwnAndHaveEveryChannel() {
    let a = buffer(1, frames: 4)
    let c = MicTap.copy(a)!
    a.floatChannelData![0][0] = 5
    XCTAssertEqual(first(c), 1)
    XCTAssertEqual(c.frameLength, 4)
    let stereo = AVAudioPCMBuffer(pcmFormat: AVAudioFormat(standardFormatWithSampleRate: 44100, channels: 2)!, frameCapacity: 8)!
    stereo.frameLength = 8
    stereo.floatChannelData![1][7] = 3
    let s = MicTap.copy(stereo)!
    XCTAssertEqual(s.floatChannelData![1][7], 3)
    XCTAssertNil(MicTap.copy(AVAudioPCMBuffer(pcmFormat: mono, frameCapacity: 8)!), "an empty buffer is not kept")
  }
}
