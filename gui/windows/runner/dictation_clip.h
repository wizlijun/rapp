#ifndef RUNNER_DICTATION_CLIP_H_
#define RUNNER_DICTATION_CLIP_H_

#include <algorithm>
#include <cstdint>
#include <deque>
#include <optional>
#include <string>
#include <vector>

namespace rapp {

// Whether an audio process path/name belongs to Doubao IME (aligned with macOS DictationClip.swift).
inline bool IsDictationApp(const std::string& path_or_name) {
  std::string lower = path_or_name;
  std::transform(lower.begin(), lower.end(), lower.begin(),
                 [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
  return lower.find("doubao") != std::string::npos;
}

// Pure state machine deciding which clipboard change belongs to a dictation recording
// (dictation-clip design 2026-12-07 sec 3, 1:1 port of Sources/RappSession/DictationClip.swift).
class DictationClip {
 public:
  enum class EventKind { kStarted, kStopped, kReady, kExpired };

  struct Event {
    EventKind kind;
    int id = 0;
  };

  // How long after a recording ends its text may still arrive.
  static constexpr double kWindowSeconds = 10.0;
  // How long a non-text clipboard update is re-checked (clear-then-write settle window).
  static constexpr double kSettleSeconds = 0.5;

  bool waiting() const { return !owed_.empty(); }

  // Window gained keyboard focus: ignore pre-existing clipboard content and any recording already in progress.
  void Resume(bool recording, uint32_t seq) {
    recording_ = recording;
    foreign_ = recording;
    owed_.clear();
    ended_at_.reset();
    seq_ = seq;
    changed_at_.reset();
  }

  // Advances state on a timer tick. `own_seq` is the clipboard sequence number of rApp's own last write.
  std::vector<Event> Tick(double now, bool on, uint32_t new_seq, uint32_t own_seq) {
    std::vector<Event> events;
    if (on != recording_) {
      recording_ = on;
      if (on) {
        if (owed_.empty()) {
          seq_ = new_seq;
        }
        ++last_id_;
        owed_.push_back(last_id_);
        ended_at_.reset();
        events.push_back({EventKind::kStarted, last_id_});
      } else if (foreign_) {
        foreign_ = false;
      } else {
        ended_at_ = now;
        events.push_back({EventKind::kStopped, 0});
      }
    }

    if (new_seq != seq_) {
      seq_ = new_seq;
      if (owed_.empty() || new_seq == own_seq) {
        changed_at_.reset();
      } else {
        changed_at_ = now;
      }
    }

    if (!owed_.empty() && changed_at_.has_value()) {
      events.push_back({EventKind::kReady, owed_.front()});
    } else if (ended_at_.has_value() && (now - *ended_at_) > kWindowSeconds) {
      for (int id : owed_) {
        events.push_back({EventKind::kExpired, id});
      }
      owed_.clear();
      ended_at_.reset();
    }
    return events;
  }

  // The text was read: this recording is owed nothing more.
  void Taken() {
    if (!owed_.empty()) {
      owed_.pop_front();
    }
    changed_at_.reset();
  }

  // Clipboard had no usable text. `is_final`: drop permanently (file/password); else retry until settle.
  void Refused(double now, bool is_final) {
    if (is_final || (now - changed_at_.value_or(now)) > kSettleSeconds) {
      changed_at_.reset();
    }
  }

 private:
  bool recording_ = false;
  bool foreign_ = false;
  std::deque<int> owed_;
  int last_id_ = 0;
  std::optional<double> ended_at_;
  uint32_t seq_ = 0;
  std::optional<double> changed_at_;
};

}  // namespace rapp

#endif  // RUNNER_DICTATION_CLIP_H_
