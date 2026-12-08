#ifndef RUNNER_DICTATION_CHANNEL_H_
#define RUNNER_DICTATION_CHANNEL_H_

#include <windows.h>

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <flutter/standard_method_codec.h>

#include <atomic>
#include <cstdint>
#include <memory>
#include <string>
#include <unordered_set>

#include "dictation_clip.h"

namespace rapp {

constexpr UINT_PTR kDictationTimerId = 0x534E;

// Windows runner channel `rapp/dictation` (aligned with macOS DictationPlugin.swift):
// While the rApp window is foreground/active and enabled, watches WASAPI capture sessions
// for Doubao IME (`doubao`) and forwards the resulting clipboard text once per recording.
class DictationChannel {
 public:
  DictationChannel(flutter::BinaryMessenger* messenger, HWND hwnd);
  ~DictationChannel();

  DictationChannel(const DictationChannel&) = delete;
  DictationChannel& operator=(const DictationChannel&) = delete;

  // Call from FlutterWindow::MessageHandler on WM_ACTIVATE / WM_SHOWWINDOW.
  void RefreshFocus();

  // Call from FlutterWindow::MessageHandler on WM_TIMER with kDictationTimerId.
  void OnTimer();

  // Records rApp's own clipboard write sequence number so it is never treated as dictation output.
  static void NoteOwnClipboardChange();

 private:
  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);
  void SetEnabled(bool on);
  bool IsWindowActive() const;
  bool IsDictationRecording();
  void ReadClipboardFor(int id, double now);
  void InvokeStart(int id);
  void InvokeStop();
  void InvokeText(int id, const std::string& text);
  void InvokeDrop(int id, const std::string& why);
  void InvokeLog(const std::string& line);

  HWND hwnd_ = nullptr;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  bool enabled_ = false;
  bool front_ = false;
  bool timer_running_ = false;
  DictationClip clip_;
  std::unordered_set<std::string> seen_apps_;

  static std::atomic<uint32_t> last_own_seq_;
};

}  // namespace rapp

#endif  // RUNNER_DICTATION_CHANNEL_H_
