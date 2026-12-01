#pragma once

#include <windows.h>

#include <atomic>
#include <cstdint>
#include <functional>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace weasel {

struct SumiCandidate {
  int index = 0;
  std::string label;
  std::string text;
  std::string comment;
};

struct SumiSnapshot {
  std::vector<SumiCandidate> candidates;
  int cursor = -1;
  bool has_prev = false;
  bool has_next = false;
};

// Client bridge for adapted Weasel (Rime) to present inline Sumi candidates inside
// opt-in Windows hosts (such as rApp) over `\\.\pipe\com.notemd.sumi.candidates.v1.<pid>`.
// Ordinary apps lack the `com.notemd.sumi.candidates.v1` HWND property and keep Weasel's
// native popup with zero IPC overhead.
class SumiCandidatesClient {
 public:
  using SelectCallback = std::function<void(int index)>;
  using PageCallback = std::function<void(bool next)>;

  SumiCandidatesClient(SelectCallback on_select, PageCallback on_page);
  ~SumiCandidatesClient();

  SumiCandidatesClient(const SumiCandidatesClient&) = delete;
  SumiCandidatesClient& operator=(const SumiCandidatesClient&) = delete;

  // Checks if `target_hwnd` (or its root owner) advertises `com.notemd.sumi.candidates.v1`.
  static bool WindowSupportsSumi(HWND target_hwnd, DWORD* out_pid = nullptr);

  // Called from WeaselServer / WeaselUI whenever composition candidates update.
  // Returns `true` when an active Sumi lease accepted the snapshot (so WeaselUI should
  // suppress its floating popup); returns `false` to fall back to Weasel's native popup.
  bool Present(HWND target_hwnd,
               const std::string& context_id,
               const SumiSnapshot& snapshot);

  // Releases any active lease (e.g., on commit, hide, focus loss, or ASCII mode).
  void Release();

  bool IsLeased() const;

 private:
  bool EnsureConnected(DWORD pid, const std::string& context_id);
  void DisconnectLocked(bool send_release);
  bool WriteLineLocked(const std::string& line);
  void ReaderLoop(HANDLE pipe, uint64_t conn_gen);

  SelectCallback on_select_;
  PageCallback on_page_;

  mutable std::mutex mu_;
  HANDLE pipe_ = INVALID_HANDLE_VALUE;
  DWORD connected_pid_ = 0;
  std::string context_;
  std::string lease_;
  uint64_t serial_ = 0;
  uint64_t conn_gen_ = 0;
  bool ready_ = false;
  std::atomic<bool> stopping_{false};
  std::thread reader_;
};

}  // namespace weasel
