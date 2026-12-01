#include "SumiCandidatesClient.h"

#include <cstdio>
#include <cstdlib>

namespace weasel {

namespace {

constexpr wchar_t kSumiPropName[] = L"com.notemd.sumi.candidates.v1";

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

std::string ExtractJsonString(const std::string& line, const std::string& key) {
  const std::string needle = "\"" + key + "\":\"";
  const size_t pos = line.find(needle);
  if (pos == std::string::npos) return {};
  size_t i = pos + needle.size();
  std::string out;
  while (i < line.size() && line[i] != '"') {
    if (line[i] == '\\' && i + 1 < line.size()) {
      ++i;
    }
    out.push_back(line[i++]);
  }
  return out;
}

bool ExtractJsonInt(const std::string& line, const std::string& key, int* out) {
  const std::string needle = "\"" + key + "\":";
  const size_t pos = line.find(needle);
  if (pos == std::string::npos) return false;
  char* end = nullptr;
  long v = std::strtol(line.c_str() + pos + needle.size(), &end, 10);
  if (end == line.c_str() + pos + needle.size()) return false;
  *out = static_cast<int>(v);
  return true;
}

bool ExtractJsonBool(const std::string& line, const std::string& key, bool* out) {
  const std::string needle = "\"" + key + "\":";
  const size_t pos = line.find(needle);
  if (pos == std::string::npos) return false;
  const size_t at = pos + needle.size();
  if (line.compare(at, 4, "true") == 0) {
    *out = true;
    return true;
  }
  if (line.compare(at, 5, "false") == 0) {
    *out = false;
    return true;
  }
  return false;
}

}  // namespace

SumiCandidatesClient::SumiCandidatesClient(SelectCallback on_select,
                                           PageCallback on_page)
    : on_select_(std::move(on_select)), on_page_(std::move(on_page)) {}

SumiCandidatesClient::~SumiCandidatesClient() {
  stopping_.store(true);
  Release();
  if (reader_.joinable()) {
    reader_.join();
  }
}

bool SumiCandidatesClient::WindowSupportsSumi(HWND target_hwnd, DWORD* out_pid) {
  if (target_hwnd == nullptr) return false;
  HWND cur = target_hwnd;
  for (int depth = 0; cur != nullptr && depth < 8; ++depth) {
    if (::GetPropW(cur, kSumiPropName) != nullptr) {
      if (out_pid != nullptr) {
        DWORD pid = 0;
        ::GetWindowThreadProcessId(cur, &pid);
        *out_pid = pid;
      }
      return true;
    }
    cur = ::GetParent(cur);
  }
  return false;
}

bool SumiCandidatesClient::IsLeased() const {
  std::lock_guard<std::mutex> lk(mu_);
  return pipe_ != INVALID_HANDLE_VALUE && ready_ && !lease_.empty();
}

void SumiCandidatesClient::Release() {
  std::lock_guard<std::mutex> lk(mu_);
  DisconnectLocked(true);
}

void SumiCandidatesClient::DisconnectLocked(bool send_release) {
  if (pipe_ != INVALID_HANDLE_VALUE) {
    if (send_release && !lease_.empty()) {
      WriteLineLocked("{\"v\":1,\"type\":\"release\",\"context\":\"" +
                      EscapeJson(context_) + "\",\"lease\":\"" +
                      EscapeJson(lease_) + "\"}\n");
    }
    ::CancelIoEx(pipe_, nullptr);
    ::CloseHandle(pipe_);
    pipe_ = INVALID_HANDLE_VALUE;
  }
  connected_pid_ = 0;
  context_.clear();
  lease_.clear();
  serial_ = 0;
  ready_ = false;
  ++conn_gen_;
}

bool SumiCandidatesClient::WriteLineLocked(const std::string& line) {
  if (pipe_ == INVALID_HANDLE_VALUE) return false;
  DWORD written = 0;
  return ::WriteFile(pipe_, line.data(), static_cast<DWORD>(line.size()),
                     &written, nullptr) != FALSE &&
         written == line.size();
}

bool SumiCandidatesClient::EnsureConnected(DWORD pid, const std::string& context_id) {
  if (pipe_ != INVALID_HANDLE_VALUE && connected_pid_ == pid &&
      context_ == context_id && ready_) {
    return true;
  }
  DisconnectLocked(true);
  if (reader_.joinable()) {
    // Allow previous reader thread to finish after CloseHandle.
    reader_.detach();
  }

  wchar_t pipe_name[128] = {};
  std::swprintf(pipe_name, sizeof(pipe_name) / sizeof(pipe_name[0]),
                L"\\\\.\\pipe\\com.notemd.sumi.candidates.v1.%lu", pid);

  HANDLE pipe = ::CreateFileW(pipe_name, GENERIC_READ | GENERIC_WRITE, 0,
                              nullptr, OPEN_EXISTING, 0, nullptr);
  if (pipe == INVALID_HANDLE_VALUE) {
    return false;
  }

  pipe_ = pipe;
  connected_pid_ = pid;
  context_ = context_id;
  serial_ = 0;
  ready_ = false;
  const uint64_t my_gen = ++conn_gen_;

  if (!WriteLineLocked("{\"v\":1,\"type\":\"hello\",\"context\":\"" +
                       EscapeJson(context_id) + "\"}\n")) {
    DisconnectLocked(false);
    return false;
  }

  // Synchronous short wait for `ready` handshake (<= 50 ms) before spawning async reader.
  std::string reply;
  char ch = 0;
  const uint64_t deadline = ::GetTickCount64() + 50;
  while (::GetTickCount64() < deadline) {
    DWORD avail = 0;
    if (!::PeekNamedPipe(pipe_, nullptr, 0, nullptr, &avail, nullptr)) {
      DisconnectLocked(false);
      return false;
    }
    if (avail == 0) {
      ::Sleep(1);
      continue;
    }
    DWORD got = 0;
    if (!::ReadFile(pipe_, &ch, 1, &got, nullptr) || got == 0) {
      DisconnectLocked(false);
      return false;
    }
    if (ch == '\n') break;
    if (ch != '\r') reply.push_back(ch);
  }

  if (ExtractJsonString(reply, "type") != "ready") {
    DisconnectLocked(false);
    return false;
  }
  lease_ = ExtractJsonString(reply, "lease");
  if (lease_.empty()) {
    DisconnectLocked(false);
    return false;
  }
  ready_ = true;

  reader_ = std::thread([this, pipe, my_gen]() { ReaderLoop(pipe, my_gen); });
  return true;
}

bool SumiCandidatesClient::Present(HWND target_hwnd,
                                   const std::string& context_id,
                                   const SumiSnapshot& snapshot) {
  DWORD pid = 0;
  if (!WindowSupportsSumi(target_hwnd, &pid) || pid == 0) {
    Release();
    return false;
  }

  std::lock_guard<std::mutex> lk(mu_);
  if (!EnsureConnected(pid, context_id)) {
    return false;
  }

  const uint64_t next_serial = ++serial_;
  std::string json = "{\"v\":1,\"type\":\"snapshot\",\"context\":\"" +
                     EscapeJson(context_) + "\",\"lease\":\"" +
                     EscapeJson(lease_) + "\",\"serial\":\"" +
                     std::to_string(next_serial) + "\",\"cursor\":" +
                     std::to_string(snapshot.cursor) + ",\"hasPrev\":" +
                     (snapshot.has_prev ? "true" : "false") + ",\"hasNext\":" +
                     (snapshot.has_next ? "true" : "false") +
                     ",\"candidates\":[";
  for (size_t i = 0; i < snapshot.candidates.size(); ++i) {
    if (i > 0) json += ",";
    const auto& c = snapshot.candidates[i];
    json += "{\"index\":" + std::to_string(c.index) + ",\"label\":\"" +
            EscapeJson(c.label) + "\",\"text\":\"" + EscapeJson(c.text) +
            "\",\"comment\":\"" + EscapeJson(c.comment) + "\"}";
  }
  json += "]}\n";

  if (!WriteLineLocked(json)) {
    DisconnectLocked(false);
    return false;
  }
  return true;
}

void SumiCandidatesClient::ReaderLoop(HANDLE pipe, uint64_t my_gen) {
  std::string buf;
  char chunk[1024];
  while (!stopping_.load()) {
    DWORD got = 0;
    if (!::ReadFile(pipe, chunk, sizeof(chunk), &got, nullptr) || got == 0) {
      break;
    }
    buf.append(chunk, got);
    for (;;) {
      const size_t nl = buf.find('\n');
      if (nl == std::string::npos) break;
      std::string line = buf.substr(0, nl);
      buf.erase(0, nl + 1);
      if (!line.empty() && line.back() == '\r') line.pop_back();

      const std::string type = ExtractJsonString(line, "type");
      if (type == "release") {
        std::lock_guard<std::mutex> lk(mu_);
        if (conn_gen_ == my_gen) {
          DisconnectLocked(false);
        }
        return;
      }
      if (type == "select") {
        int index = -1;
        if (ExtractJsonInt(line, "index", &index) && index >= 0 && on_select_) {
          on_select_(index);
        }
      } else if (type == "page") {
        bool next = false;
        if (ExtractJsonBool(line, "next", &next) && on_page_) {
          on_page_(next);
        }
      }
    }
  }
  std::lock_guard<std::mutex> lk(mu_);
  if (conn_gen_ == my_gen) {
    DisconnectLocked(false);
  }
}

}  // namespace weasel
