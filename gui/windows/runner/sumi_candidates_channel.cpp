#include "sumi_candidates_channel.h"

#include <aclapi.h>
#include <flutter/standard_method_codec.h>
#include <sddl.h>

#include <algorithm>
#include <cctype>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <set>

namespace rapp {

namespace {

constexpr char kChannelName[] = "rapp/windows_candidates";
constexpr wchar_t kSumiPropName[] = L"com.notemd.sumi.candidates.v1";
constexpr size_t kMaxLineBytes = 256u * 1024u;
constexpr size_t kMaxCandidates = 512u;
constexpr size_t kMaxFieldBytes = 32768u;
constexpr uint64_t kDartHeartbeatTimeoutMs = 1500u;
constexpr uint64_t kClientHeartbeatTimeoutMs = 2000u;

std::string EscapeJson(const std::string& s) {
  std::string out;
  out.reserve(s.size() + 8);
  for (unsigned char c : s) {
    switch (c) {
      case '\\': out += "\\\\"; break;
      case '"': out += "\\\""; break;
      case '\n': out += "\\n"; break;
      case '\r': out += "\\r"; break;
      case '\t': out += "\\t"; break;
      default:
        if (c < 0x20) {
          char buf[8];
          std::snprintf(buf, sizeof(buf), "\\u%04x", c);
          out += buf;
        } else {
          out.push_back(static_cast<char>(c));
        }
    }
  }
  return out;
}

// Minimal strict JSON parser for v1 Sumi candidate messages (no external deps).
class JsonParser {
 public:
  explicit JsonParser(const std::string& s) : s_(s) {}

  void SkipWs() {
    while (pos_ < s_.size() &&
           (s_[pos_] == ' ' || s_[pos_] == '\t' || s_[pos_] == '\r' || s_[pos_] == '\n')) {
      ++pos_;
    }
  }

  bool Consume(char c) {
    SkipWs();
    if (pos_ < s_.size() && s_[pos_] == c) {
      ++pos_;
      return true;
    }
    return false;
  }

  bool Peek(char c) {
    SkipWs();
    return pos_ < s_.size() && s_[pos_] == c;
  }

  bool ParseString(std::string* out) {
    SkipWs();
    if (pos_ >= s_.size() || s_[pos_] != '"') return false;
    ++pos_;
    out->clear();
    while (pos_ < s_.size()) {
      char c = s_[pos_++];
      if (c == '"') return true;
      if (static_cast<unsigned char>(c) < 0x20) return false;
      if (c == '\\') {
        if (pos_ >= s_.size()) return false;
        char e = s_[pos_++];
        switch (e) {
          case '"': out->push_back('"'); break;
          case '\\': out->push_back('\\'); break;
          case '/': out->push_back('/'); break;
          case 'b': out->push_back('\b'); break;
          case 'f': out->push_back('\f'); break;
          case 'n': out->push_back('\n'); break;
          case 'r': out->push_back('\r'); break;
          case 't': out->push_back('\t'); break;
          case 'u': {
            if (pos_ + 4 > s_.size()) return false;
            unsigned int cp = 0;
            for (int i = 0; i < 4; ++i) {
              char h = s_[pos_++];
              cp <<= 4;
              if (h >= '0' && h <= '9') cp |= static_cast<unsigned int>(h - '0');
              else if (h >= 'a' && h <= 'f') cp |= static_cast<unsigned int>(h - 'a' + 10);
              else if (h >= 'A' && h <= 'F') cp |= static_cast<unsigned int>(h - 'A' + 10);
              else return false;
            }
            // Handle UTF-16 surrogate pairs.
            if (cp >= 0xD800 && cp <= 0xDBFF && pos_ + 6 <= s_.size() &&
                s_[pos_] == '\\' && s_[pos_ + 1] == 'u') {
              unsigned int low = 0;
              bool ok = true;
              for (int i = 0; i < 4; ++i) {
                char h = s_[pos_ + 2 + i];
                low <<= 4;
                if (h >= '0' && h <= '9') low |= static_cast<unsigned int>(h - '0');
                else if (h >= 'a' && h <= 'f') low |= static_cast<unsigned int>(h - 'a' + 10);
                else if (h >= 'A' && h <= 'F') low |= static_cast<unsigned int>(h - 'A' + 10);
                else ok = false;
              }
              if (ok && low >= 0xDC00 && low <= 0xDFFF) {
                pos_ += 6;
                cp = 0x10000 + (((cp - 0xD800) << 10) | (low - 0xDC00));
              }
            }
            AppendUtf8(out, cp);
            break;
          }
          default: return false;
        }
      } else {
        out->push_back(c);
      }
      if (out->size() > kMaxFieldBytes) return false;
    }
    return false;
  }

  bool ParseInt64(int64_t* out) {
    SkipWs();
    if (pos_ >= s_.size()) return false;
    size_t start = pos_;
    if (s_[pos_] == '-') ++pos_;
    if (pos_ >= s_.size() || !std::isdigit(static_cast<unsigned char>(s_[pos_]))) {
      pos_ = start;
      return false;
    }
    while (pos_ < s_.size() && std::isdigit(static_cast<unsigned char>(s_[pos_]))) {
      ++pos_;
    }
    if (pos_ < s_.size() && (s_[pos_] == '.' || s_[pos_] == 'e' || s_[pos_] == 'E')) {
      return false;
    }
    std::string num = s_.substr(start, pos_ - start);
    char* end = nullptr;
    long long v = std::strtoll(num.c_str(), &end, 10);
    if (end == nullptr || *end != '\0') return false;
    *out = static_cast<int64_t>(v);
    return true;
  }

  bool ParseBool(bool* out) {
    SkipWs();
    if (s_.compare(pos_, 4, "true") == 0) {
      pos_ += 4;
      *out = true;
      return true;
    }
    if (s_.compare(pos_, 5, "false") == 0) {
      pos_ += 5;
      *out = false;
      return true;
    }
    return false;
  }

  bool SkipValue(int depth = 0) {
    if (depth > 8) return false;
    SkipWs();
    if (pos_ >= s_.size()) return false;
    char c = s_[pos_];
    if (c == '"') {
      std::string dummy;
      return ParseString(&dummy);
    }
    if (c == '{') {
      ++pos_;
      if (Consume('}')) return true;
      for (;;) {
        std::string k;
        if (!ParseString(&k) || !Consume(':') || !SkipValue(depth + 1)) return false;
        if (Consume('}')) return true;
        if (!Consume(',')) return false;
      }
    }
    if (c == '[') {
      ++pos_;
      if (Consume(']')) return true;
      for (;;) {
        if (!SkipValue(depth + 1)) return false;
        if (Consume(']')) return true;
        if (!Consume(',')) return false;
      }
    }
    if (s_.compare(pos_, 4, "true") == 0) { pos_ += 4; return true; }
    if (s_.compare(pos_, 5, "false") == 0) { pos_ += 5; return true; }
    if (s_.compare(pos_, 4, "null") == 0) { pos_ += 4; return true; }
    // Number
    size_t start = pos_;
    if (s_[pos_] == '-') ++pos_;
    while (pos_ < s_.size() &&
           (std::isdigit(static_cast<unsigned char>(s_[pos_])) ||
            s_[pos_] == '.' || s_[pos_] == 'e' || s_[pos_] == 'E' ||
            s_[pos_] == '+' || s_[pos_] == '-')) {
      ++pos_;
    }
    return pos_ > start;
  }

 private:
  static void AppendUtf8(std::string* out, unsigned int cp) {
    if (cp <= 0x7F) {
      out->push_back(static_cast<char>(cp));
    } else if (cp <= 0x7FF) {
      out->push_back(static_cast<char>(0xC0 | (cp >> 6)));
      out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    } else if (cp <= 0xFFFF) {
      out->push_back(static_cast<char>(0xE0 | (cp >> 12)));
      out->push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
      out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    } else if (cp <= 0x10FFFF) {
      out->push_back(static_cast<char>(0xF0 | (cp >> 18)));
      out->push_back(static_cast<char>(0x80 | ((cp >> 12) & 0x3F)));
      out->push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
      out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    }
  }

  const std::string& s_;
  size_t pos_ = 0;
};

bool ParseSerialU64(const std::string& s, uint64_t* out) {
  if (s.empty() || s.size() > 20) return false;
  uint64_t v = 0;
  for (char c : s) {
    if (c < '0' || c > '9') return false;
    uint64_t d = static_cast<uint64_t>(c - '0');
    if (v > (UINT64_MAX - d) / 10) return false;
    v = v * 10 + d;
  }
  if (v == 0) return false;
  *out = v;
  return true;
}

std::wstring PipeNameForCurrentProcess() {
  wchar_t buf[128] = {};
  std::swprintf(buf, sizeof(buf) / sizeof(buf[0]),
                L"\\\\.\\pipe\\com.notemd.sumi.candidates.v1.%lu",
                ::GetCurrentProcessId());
  return std::wstring(buf);
}

// Builds a SECURITY_ATTRIBUTES granting access only to the current user (same-user local IPC).
bool CreateCurrentUserSecurityDescriptor(PSECURITY_DESCRIPTOR* out_sd) {
  *out_sd = nullptr;
  HANDLE token = nullptr;
  if (!::OpenProcessToken(::GetCurrentProcess(), TOKEN_QUERY, &token)) {
    return false;
  }
  DWORD len = 0;
  ::GetTokenInformation(token, TokenUser, nullptr, 0, &len);
  std::vector<uint8_t> buf(len);
  bool ok = len > 0 && ::GetTokenInformation(token, TokenUser, buf.data(), len, &len);
  ::CloseHandle(token);
  if (!ok) return false;

  auto* user = reinterpret_cast<TOKEN_USER*>(buf.data());
  LPWSTR sid_str = nullptr;
  if (!::ConvertSidToStringSidW(user->User.Sid, &sid_str)) {
    return false;
  }
  // D:(A;;GA;;;<user-sid>) -> Allow Generic All to current user only.
  std::wstring sddl = L"D:(A;;GA;;;";
  sddl += sid_str;
  sddl += L")";
  ::LocalFree(sid_str);

  return ::ConvertStringSecurityDescriptorToSecurityDescriptorW(
             sddl.c_str(), SDDL_REVISION_1, out_sd, nullptr) != FALSE;
}

std::string MapString(const flutter::EncodableMap& m, const char* key) {
  auto it = m.find(flutter::EncodableValue(key));
  if (it == m.end()) return {};
  if (const auto* s = std::get_if<std::string>(&it->second)) return *s;
  return {};
}

int64_t MapInt(const flutter::EncodableMap& m, const char* key) {
  auto it = m.find(flutter::EncodableValue(key));
  if (it == m.end()) return 0;
  if (const auto* v32 = std::get_if<int32_t>(&it->second)) return *v32;
  if (const auto* v64 = std::get_if<int64_t>(&it->second)) return *v64;
  return 0;
}

bool MapBool(const flutter::EncodableMap& m, const char* key) {
  auto it = m.find(flutter::EncodableValue(key));
  if (it == m.end()) return false;
  if (const auto* b = std::get_if<bool>(&it->second)) return *b;
  return false;
}

}  // namespace

SumiCandidatesChannel::SumiCandidatesChannel(flutter::BinaryMessenger* messenger,
                                             HWND hwnd)
    : hwnd_(hwnd),
      channel_(std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          messenger, kChannelName,
          &flutter::StandardMethodCodec::GetInstance())) {
  channel_->SetMethodCallHandler(
      [this](const auto& call, auto result) {
        HandleMethodCall(call, std::move(result));
      });
  if (hwnd_ != nullptr) {
    ::SetTimer(hwnd_, kSumiCandidatesTimerId, 100, nullptr);
  }
  pipe_thread_ = std::thread([this]() { PipeServerLoop(); });
}

SumiCandidatesChannel::~SumiCandidatesChannel() {
  stop_.store(true);
  if (hwnd_ != nullptr) {
    ::KillTimer(hwnd_, kSumiCandidatesTimerId);
    UpdateWindowProp(false);
  }
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
  }
  // Wake the blocking ConnectNamedPipe call with a quick local probe connection.
  {
    std::lock_guard<std::mutex> lk(write_mu_);
    if (client_pipe_ != INVALID_HANDLE_VALUE) {
      ::CancelIoEx(client_pipe_, nullptr);
    }
  }
  const std::wstring name = PipeNameForCurrentProcess();
  HANDLE wake = ::CreateFileW(name.c_str(), GENERIC_READ | GENERIC_WRITE, 0,
                              nullptr, OPEN_EXISTING, 0, nullptr);
  if (wake != INVALID_HANDLE_VALUE) {
    ::CloseHandle(wake);
  }
  if (pipe_thread_.joinable()) {
    pipe_thread_.join();
  }
}

bool SumiCandidatesChannel::IsWindowActive() const {
  if (hwnd_ == nullptr) return false;
  if (!::IsWindowVisible(hwnd_)) return false;
  HWND fg = ::GetForegroundWindow();
  return fg == hwnd_ || (fg != nullptr && ::IsChild(hwnd_, fg));
}

std::string SumiCandidatesChannel::ActiveEligibleEditor() const {
  if (!IsWindowActive()) return {};
  const uint64_t now = ::GetTickCount64();
  for (const auto& kv : editors_) {
    const auto& e = kv.second;
    if (e.active && e.capacity && (now - e.last_alive_ms) < kDartHeartbeatTimeoutMs) {
      return kv.first;
    }
  }
  return {};
}

void SumiCandidatesChannel::UpdateWindowProp(bool eligible) {
  if (hwnd_ == nullptr || prop_advertised_ == eligible) return;
  prop_advertised_ = eligible;
  if (eligible) {
    ::SetPropW(hwnd_, kSumiPropName, reinterpret_cast<HANDLE>(static_cast<uintptr_t>(1)));
  } else {
    ::RemovePropW(hwnd_, kSumiPropName);
  }
}

void SumiCandidatesChannel::SyncEligibility() {
  const std::string active_id = ActiveEligibleEditor();
  UpdateWindowProp(!active_id.empty());
  if (!lease_id_.empty()) {
    const uint64_t now = ::GetTickCount64();
    const bool editor_changed = active_id != lease_editor_;
    const bool epoch_changed =
        !active_id.empty() && editors_[active_id].epoch != lease_epoch_;
    const bool client_timed_out = (now - lease_last_seen_ms_) > kClientHeartbeatTimeoutMs;
    if (active_id.empty() || editor_changed || epoch_changed || client_timed_out) {
      ReleaseLeaseLocked(true, true);
    }
  }
}

void SumiCandidatesChannel::ReleaseLeaseLocked(bool notify_client, bool clear_flutter) {
  if (lease_id_.empty()) return;
  const std::string old_editor = lease_editor_;
  const int64_t old_epoch = lease_epoch_;
  const std::string old_ctx = lease_context_;
  const std::string old_lease = lease_id_;
  const uint64_t next_serial = lease_serial_ + 1;

  lease_editor_.clear();
  lease_epoch_ = 0;
  lease_id_.clear();
  lease_context_.clear();
  lease_serial_ = 0;
  lease_last_seen_ms_ = 0;

  if (notify_client) {
    SendPipeJson("{\"v\":1,\"type\":\"release\",\"context\":\"" +
                 EscapeJson(old_ctx) + "\",\"lease\":\"" +
                 EscapeJson(old_lease) + "\"}\n");
  }
  if (clear_flutter && !old_editor.empty() && editors_.count(old_editor) > 0) {
    SumiCandidateSnapshot empty;
    empty.token = old_lease;
    empty.serial = next_serial;
    empty.cursor = -1;
    PushCandidatesToFlutter(old_editor, old_epoch, empty);
  }
}

void SumiCandidatesChannel::SendPipeJson(const std::string& json_line) {
  std::lock_guard<std::mutex> lk(write_mu_);
  if (client_pipe_ == INVALID_HANDLE_VALUE) return;
  DWORD written = 0;
  ::WriteFile(client_pipe_, json_line.data(),
              static_cast<DWORD>(json_line.size()), &written, nullptr);
}

void SumiCandidatesChannel::PushCandidatesToFlutter(
    const std::string& editor_id,
    int64_t epoch,
    const SumiCandidateSnapshot& snap) {
  if (!channel_) return;
  flutter::EncodableList rows;
  rows.reserve(snap.rows.size());
  for (const auto& item : snap.rows) {
    flutter::EncodableMap r;
    r[flutter::EncodableValue("index")] = flutter::EncodableValue(item.index);
    r[flutter::EncodableValue("label")] = flutter::EncodableValue(item.label);
    r[flutter::EncodableValue("text")] = flutter::EncodableValue(item.text);
    rows.emplace_back(std::move(r));
  }
  flutter::EncodableMap args;
  args[flutter::EncodableValue("editor")] = flutter::EncodableValue(editor_id);
  args[flutter::EncodableValue("epoch")] = flutter::EncodableValue(epoch);
  args[flutter::EncodableValue("token")] = flutter::EncodableValue(snap.token);
  args[flutter::EncodableValue("serial")] =
      flutter::EncodableValue(std::to_string(snap.serial));
  args[flutter::EncodableValue("cursor")] = flutter::EncodableValue(snap.cursor);
  args[flutter::EncodableValue("previous")] = flutter::EncodableValue(snap.has_prev);
  args[flutter::EncodableValue("next")] = flutter::EncodableValue(snap.has_next);
  args[flutter::EncodableValue("rows")] = flutter::EncodableValue(std::move(rows));
  channel_->InvokeMethod("candidates",
                         std::make_unique<flutter::EncodableValue>(std::move(args)));
}

void SumiCandidatesChannel::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();
  const auto* args = std::get_if<flutter::EncodableMap>(call.arguments());
  if (args == nullptr) {
    result->Success();
    return;
  }
  const std::string id = MapString(*args, "editor");
  if (id.empty() || id.size() > 128) {
    result->Error("candidates", "Invalid editor");
    return;
  }

  if (method == "dispose") {
    if (lease_editor_ == id) {
      ReleaseLeaseLocked(true, false);
    }
    editors_.erase(id);
    SyncEligibility();
    result->Success();
    return;
  }

  if (method == "state") {
    auto& e = editors_[id];
    const int64_t epoch = MapInt(*args, "epoch");
    if (epoch >= e.epoch) {
      if (epoch != e.epoch && lease_editor_ == id) {
        ReleaseLeaseLocked(true, false);
      }
      e.epoch = epoch;
      e.active = MapBool(*args, "active");
      e.capacity = MapBool(*args, "capacity");
      e.composing = MapBool(*args, "composing");
      e.last_alive_ms = ::GetTickCount64();
      SyncEligibility();
    }
    result->Success();
    return;
  }

  // Action ack / select / page from Flutter to Weasel.
  const int64_t epoch = MapInt(*args, "epoch");
  const std::string token = MapString(*args, "token");
  const std::string serial = MapString(*args, "serial");
  uint64_t serial_num = 0;
  if (!lease_id_.empty() && id == lease_editor_ && epoch == lease_epoch_ &&
      token == lease_id_ && ParseSerialU64(serial, &serial_num)) {
    if (method == "rendered") {
      SendPipeJson("{\"v\":1,\"type\":\"rendered\",\"context\":\"" +
                   EscapeJson(lease_context_) + "\",\"lease\":\"" +
                   EscapeJson(lease_id_) + "\",\"serial\":\"" + serial + "\"}\n");
    } else if (method == "select") {
      const int64_t index = MapInt(*args, "index");
      SendPipeJson("{\"v\":1,\"type\":\"select\",\"context\":\"" +
                   EscapeJson(lease_context_) + "\",\"lease\":\"" +
                   EscapeJson(lease_id_) + "\",\"serial\":\"" + serial +
                   "\",\"index\":" + std::to_string(index) + "}\n");
    } else if (method == "page") {
      const bool next = MapBool(*args, "next");
      SendPipeJson("{\"v\":1,\"type\":\"page\",\"context\":\"" +
                   EscapeJson(lease_context_) + "\",\"lease\":\"" +
                   EscapeJson(lease_id_) + "\",\"serial\":\"" + serial +
                   "\",\"next\":" + (next ? "true" : "false") + "}\n");
    }
  }
  result->Success();
}

void SumiCandidatesChannel::DrainPipeEvents() {
  std::deque<IncomingMessage> batch;
  {
    std::lock_guard<std::mutex> lk(queue_mu_);
    batch.swap(incoming_);
  }

  const uint64_t now = ::GetTickCount64();
  for (const auto& msg : batch) {
    if (msg.type == "__disconnect__") {
      ReleaseLeaseLocked(false, true);
      continue;
    }
    if (msg.type == "hello") {
      const std::string active_id = ActiveEligibleEditor();
      if (active_id.empty()) {
        SendPipeJson("{\"v\":1,\"type\":\"release\",\"context\":\"" +
                     EscapeJson(msg.context) + "\"}\n");
        continue;
      }
      const int64_t active_epoch = editors_[active_id].epoch;
      if (!lease_id_.empty() && lease_editor_ == active_id &&
          lease_epoch_ == active_epoch && lease_context_ == msg.context) {
        lease_last_seen_ms_ = now;
        SendPipeJson("{\"v\":1,\"type\":\"ready\",\"context\":\"" +
                     EscapeJson(lease_context_) + "\",\"lease\":\"" +
                     EscapeJson(lease_id_) + "\"}\n");
        continue;
      }
      ReleaseLeaseLocked(true, true);
      lease_editor_ = active_id;
      lease_epoch_ = active_epoch;
      lease_context_ = msg.context;
      lease_id_ = "win-" + std::to_string(::GetCurrentProcessId()) + "-" +
                  std::to_string(++lease_seq_);
      lease_serial_ = 0;
      lease_last_seen_ms_ = now;
      SendPipeJson("{\"v\":1,\"type\":\"ready\",\"context\":\"" +
                   EscapeJson(lease_context_) + "\",\"lease\":\"" +
                   EscapeJson(lease_id_) + "\"}\n");
      continue;
    }

    if (lease_id_.empty() || msg.context != lease_context_ ||
        msg.lease != lease_id_) {
      continue;
    }
    if (ActiveEligibleEditor() != lease_editor_ ||
        editors_[lease_editor_].epoch != lease_epoch_) {
      ReleaseLeaseLocked(true, true);
      continue;
    }
    lease_last_seen_ms_ = now;

    if (msg.type == "release") {
      ReleaseLeaseLocked(false, true);
    } else if (msg.type == "ping") {
      SendPipeJson("{\"v\":1,\"type\":\"pong\",\"context\":\"" +
                   EscapeJson(lease_context_) + "\",\"lease\":\"" +
                   EscapeJson(lease_id_) + "\"}\n");
    } else if (msg.type == "snapshot") {
      if (msg.serial <= lease_serial_) continue;
      lease_serial_ = msg.serial;
      SumiCandidateSnapshot snap;
      snap.token = lease_id_;
      snap.serial = msg.serial;
      snap.cursor = msg.cursor;
      snap.has_prev = msg.has_prev;
      snap.has_next = msg.has_next;
      snap.rows = msg.candidates;
      PushCandidatesToFlutter(lease_editor_, lease_epoch_, snap);
    }
  }
}

bool SumiCandidatesChannel::ParseIncomingLine(const std::string& line,
                                              IncomingMessage* out) {
  if (line.empty() || line.size() > kMaxLineBytes) return false;
  JsonParser p(line);
  if (!p.Consume('{')) return false;
  if (p.Consume('}')) return false;

  int64_t version = 0;
  bool has_version = false;
  std::string serial_str;

  for (;;) {
    std::string key;
    if (!p.ParseString(&key) || !p.Consume(':')) return false;
    if (key == "v") {
      if (!p.ParseInt64(&version)) return false;
      has_version = true;
    } else if (key == "type") {
      if (!p.ParseString(&out->type)) return false;
    } else if (key == "context") {
      if (!p.ParseString(&out->context)) return false;
    } else if (key == "lease") {
      if (!p.ParseString(&out->lease)) return false;
    } else if (key == "serial") {
      if (!p.ParseString(&serial_str)) return false;
    } else if (key == "cursor") {
      if (!p.ParseInt64(&out->cursor)) return false;
    } else if (key == "hasPrev") {
      if (!p.ParseBool(&out->has_prev)) return false;
    } else if (key == "hasNext") {
      if (!p.ParseBool(&out->has_next)) return false;
    } else if (key == "candidates") {
      if (!p.Consume('[')) return false;
      if (!p.Consume(']')) {
        std::set<int64_t> seen_idx;
        for (;;) {
          if (out->candidates.size() >= kMaxCandidates) return false;
          if (!p.Consume('{')) return false;
          SumiCandidateItem item;
          bool has_idx = false, has_text = false, has_label = false;
          if (!p.Consume('}')) {
            for (;;) {
              std::string ck;
              if (!p.ParseString(&ck) || !p.Consume(':')) return false;
              if (ck == "index") {
                if (!p.ParseInt64(&item.index)) return false;
                has_idx = true;
              } else if (ck == "text") {
                if (!p.ParseString(&item.text)) return false;
                has_text = true;
              } else if (ck == "label") {
                if (!p.ParseString(&item.label)) return false;
                has_label = true;
              } else if (ck == "comment") {
                if (!p.ParseString(&item.comment)) return false;
              } else {
                if (!p.SkipValue()) return false;
              }
              if (p.Consume('}')) break;
              if (!p.Consume(',')) return false;
            }
          }
          if (!has_idx || !has_text || !has_label || item.index < 0 ||
              item.index >= static_cast<int64_t>(kMaxCandidates) ||
              !seen_idx.insert(item.index).second) {
            return false;
          }
          out->candidates.push_back(std::move(item));
          if (p.Consume(']')) break;
          if (!p.Consume(',')) return false;
        }
      }
    } else {
      if (!p.SkipValue()) return false;
    }
    if (p.Consume('}')) break;
    if (!p.Consume(',')) return false;
  }

  if (!has_version || version != 1) return false;
  if (out->context.empty() || out->context.size() > 128) return false;
  if (out->type == "snapshot") {
    if (!ParseSerialU64(serial_str, &out->serial)) return false;
    if (out->cursor < -1 || out->cursor >= static_cast<int64_t>(kMaxCandidates)) {
      return false;
    }
  } else if (out->type != "hello" && out->type != "ping" && out->type != "release") {
    return false;
  }
  return true;
}

void SumiCandidatesChannel::PipeServerLoop() {
  const std::wstring name = PipeNameForCurrentProcess();
  PSECURITY_DESCRIPTOR sd = nullptr;
  SECURITY_ATTRIBUTES sa = {};
  SECURITY_ATTRIBUTES* sa_ptr = nullptr;
  if (CreateCurrentUserSecurityDescriptor(&sd)) {
    sa.nLength = sizeof(SECURITY_ATTRIBUTES);
    sa.lpSecurityDescriptor = sd;
    sa.bInheritHandle = FALSE;
    sa_ptr = &sa;
  }

  while (!stop_.load()) {
    HANDLE pipe = ::CreateNamedPipeW(
        name.c_str(),
        PIPE_ACCESS_DUPLEX,
        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
        1,
        65536,
        65536,
        0,
        sa_ptr);
    if (pipe == INVALID_HANDLE_VALUE) {
      ::Sleep(250);
      continue;
    }
    const BOOL connected =
        ::ConnectNamedPipe(pipe, nullptr) || ::GetLastError() == ERROR_PIPE_CONNECTED;
    if (connected && !stop_.load()) {
      HandleClientPipe(pipe);
    }
    ::FlushFileBuffers(pipe);
    ::DisconnectNamedPipe(pipe);
    ::CloseHandle(pipe);
  }

  if (sd != nullptr) {
    ::LocalFree(sd);
  }
}

void SumiCandidatesChannel::HandleClientPipe(HANDLE pipe) {
  {
    std::lock_guard<std::mutex> lk(write_mu_);
    client_pipe_ = pipe;
  }

  std::string buffer;
  char chunk[4096];
  while (!stop_.load()) {
    DWORD got = 0;
    if (!::ReadFile(pipe, chunk, sizeof(chunk), &got, nullptr) || got == 0) {
      break;
    }
    buffer.append(chunk, got);
    if (buffer.size() > kMaxLineBytes) {
      break;
    }
    for (;;) {
      const size_t nl = buffer.find('\n');
      if (nl == std::string::npos) break;
      std::string line = buffer.substr(0, nl);
      buffer.erase(0, nl + 1);
      if (!line.empty() && line.back() == '\r') line.pop_back();
      IncomingMessage msg;
      if (ParseIncomingLine(line, &msg)) {
        {
          std::lock_guard<std::mutex> lk(queue_mu_);
          incoming_.push_back(std::move(msg));
        }
        if (hwnd_ != nullptr) {
          ::PostMessageW(hwnd_, kWmSumiCandidatesEvent, 0, 0);
        }
      }
    }
  }

  {
    std::lock_guard<std::mutex> lk(write_mu_);
    client_pipe_ = INVALID_HANDLE_VALUE;
  }
  if (!stop_.load()) {
    IncomingMessage disc;
    disc.type = "__disconnect__";
    {
      std::lock_guard<std::mutex> lk(queue_mu_);
      incoming_.push_back(std::move(disc));
    }
    if (hwnd_ != nullptr) {
      ::PostMessageW(hwnd_, kWmSumiCandidatesEvent, 0, 0);
    }
  }
}

}  // namespace rapp
