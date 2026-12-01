#ifndef RUNNER_SUMI_CANDIDATES_CHANNEL_H_
#define RUNNER_SUMI_CANDIDATES_CHANNEL_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>

#include <atomic>
#include <cstdint>
#include <deque>
#include <map>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace rapp {

// Custom Win32 message posted from the Named Pipe I/O thread to marshal events onto the UI thread.
constexpr UINT kWmSumiCandidatesEvent = WM_APP + 0x42;
constexpr UINT_PTR kSumiCandidatesTimerId = 0x534D;

struct SumiCandidateItem {
  int64_t index = 0;
  std::string label;
  std::string text;
  std::string comment;
};

struct SumiCandidateSnapshot {
  std::string token;
  uint64_t serial = 0;
  int64_t cursor = -1;
  bool has_prev = false;
  bool has_next = false;
  std::vector<SumiCandidateItem> rows;
};

// Windows Sumi candidate bridge (`rapp/windows_candidates` + Named Pipe
// `\\.\pipe\com.notemd.sumi.candidates.v1.<pid>`), aligned with macOS Sumi/candidates-bridge.h
// and Linux SumiCandidates1 for adapted Weasel (Rime) IMEs.
class SumiCandidatesChannel {
 public:
  SumiCandidatesChannel(flutter::BinaryMessenger* messenger, HWND hwnd);
  ~SumiCandidatesChannel();

  SumiCandidatesChannel(const SumiCandidatesChannel&) = delete;
  SumiCandidatesChannel& operator=(const SumiCandidatesChannel&) = delete;

  // Call from FlutterWindow::MessageHandler on WM_ACTIVATE / WM_SHOWWINDOW / WM_TIMER.
  void SyncEligibility();
  // Call from FlutterWindow::MessageHandler on kWmSumiCandidatesEvent.
  void DrainPipeEvents();

 private:
  struct EditorState {
    int64_t epoch = 0;
    bool active = false;
    bool capacity = false;
    bool composing = false;
    uint64_t last_alive_ms = 0;
  };

  struct IncomingMessage {
    std::string type;
    std::string context;
    std::string lease;
    uint64_t serial = 0;
    int64_t cursor = -1;
    bool has_prev = false;
    bool has_next = false;
    std::vector<SumiCandidateItem> candidates;
  };

  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  bool IsWindowActive() const;
  std::string ActiveEligibleEditor() const;
  void UpdateWindowProp(bool eligible);
  void ReleaseLeaseLocked(bool notify_client, bool clear_flutter);
  void SendPipeJson(const std::string& json_line);
  void PushCandidatesToFlutter(const std::string& editor_id,
                               int64_t epoch,
                               const SumiCandidateSnapshot& snap);

  void PipeServerLoop();
  void HandleClientPipe(HANDLE pipe);
  static bool ParseIncomingLine(const std::string& line, IncomingMessage* out);

  HWND hwnd_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  std::map<std::string, EditorState> editors_;

  // Active lease state (accessed on UI thread).
  std::string lease_editor_;
  int64_t lease_epoch_ = 0;
  std::string lease_id_;
  std::string lease_context_;
  uint64_t lease_serial_ = 0;
  uint64_t lease_last_seen_ms_ = 0;
  bool prop_advertised_ = false;
  uint64_t lease_seq_ = 0;

  // Pipe thread synchronization.
  std::atomic<bool> stop_{false};
  std::thread pipe_thread_;
  std::mutex queue_mu_;
  std::deque<IncomingMessage> incoming_;
  std::mutex write_mu_;
  HANDLE client_pipe_ = INVALID_HANDLE_VALUE;
};

}  // namespace rapp

#endif  // RUNNER_SUMI_CANDIDATES_CHANNEL_H_
