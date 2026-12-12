#include "unlock_channel.h"

#include <flutter/standard_method_codec.h>
#include <windows.h>
#include <wincred.h>

#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

namespace rapp {

namespace {

constexpr char kChannelName[] = "rapp/unlock";
constexpr size_t kMaxPasswordBytes = 1024;

void ZeroString(std::string* s) {
  if (s != nullptr && !s->empty()) {
    ::SecureZeroMemory(&(*s)[0], s->size());
    s->clear();
  }
}

bool Utf8ToWide(const std::string& utf8, std::wstring* out) {
  if (utf8.empty()) {
    out->clear();
    return true;
  }
  int len = ::MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, utf8.data(),
                                  static_cast<int>(utf8.size()), nullptr, 0);
  if (len <= 0) {
    return false;
  }
  out->assign(static_cast<size_t>(len), L'\0');
  int written = ::MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS,
                                      utf8.data(),
                                      static_cast<int>(utf8.size()),
                                      &(*out)[0], len);
  return written == len;
}

std::string JsonEscape(const std::string& s) {
  std::string out;
  out.reserve(s.size() + 8);
  for (unsigned char c : s) {
    switch (c) {
      case '"':
        out += "\\\"";
        break;
      case '\\':
        out += "\\\\";
        break;
      case '\b':
        out += "\\b";
        break;
      case '\f':
        out += "\\f";
        break;
      case '\n':
        out += "\\n";
        break;
      case '\r':
        out += "\\r";
        break;
      case '\t':
        out += "\\t";
        break;
      default:
        if (c < 0x20) {
          char buf[8];
          std::snprintf(buf, sizeof(buf), "\\u%04x", static_cast<unsigned>(c));
          out += buf;
        } else {
          out.push_back(static_cast<char>(c));
        }
        break;
    }
  }
  return out;
}

bool HexVal(char c, unsigned* v) {
  if (c >= '0' && c <= '9') {
    *v = static_cast<unsigned>(c - '0');
    return true;
  }
  if (c >= 'a' && c <= 'f') {
    *v = static_cast<unsigned>(10 + (c - 'a'));
    return true;
  }
  if (c >= 'A' && c <= 'F') {
    *v = static_cast<unsigned>(10 + (c - 'A'));
    return true;
  }
  return false;
}

void AppendUtf8CodePoint(uint32_t cp, std::string* out) {
  if (cp <= 0x7F) {
    out->push_back(static_cast<char>(cp));
  } else if (cp <= 0x7FF) {
    out->push_back(static_cast<char>(0xC0 | ((cp >> 6) & 0x1F)));
    out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  } else if (cp <= 0xFFFF) {
    out->push_back(static_cast<char>(0xE0 | ((cp >> 12) & 0x0F)));
    out->push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
    out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  } else if (cp <= 0x10FFFF) {
    out->push_back(static_cast<char>(0xF0 | ((cp >> 18) & 0x07)));
    out->push_back(static_cast<char>(0x80 | ((cp >> 12) & 0x3F)));
    out->push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
    out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  }
}

void SkipWs(const std::string& s, size_t* i) {
  while (*i < s.size() &&
         (s[*i] == ' ' || s[*i] == '\t' || s[*i] == '\r' || s[*i] == '\n')) {
    ++(*i);
  }
}

bool ParseJsonString(const std::string& s, size_t* i, std::string* out) {
  if (*i >= s.size() || s[*i] != '"') {
    return false;
  }
  ++(*i);
  out->clear();
  while (*i < s.size()) {
    char c = s[(*i)++];
    if (c == '"') {
      return true;
    }
    if (c == '\\') {
      if (*i >= s.size()) {
        return false;
      }
      char e = s[(*i)++];
      switch (e) {
        case '"':
          out->push_back('"');
          break;
        case '\\':
          out->push_back('\\');
          break;
        case '/':
          out->push_back('/');
          break;
        case 'b':
          out->push_back('\b');
          break;
        case 'f':
          out->push_back('\f');
          break;
        case 'n':
          out->push_back('\n');
          break;
        case 'r':
          out->push_back('\r');
          break;
        case 't':
          out->push_back('\t');
          break;
        case 'u': {
          if (*i + 4 > s.size()) {
            return false;
          }
          uint32_t cp = 0;
          for (int k = 0; k < 4; ++k) {
            unsigned d = 0;
            if (!HexVal(s[(*i)++], &d)) {
              return false;
            }
            cp = (cp << 4) | d;
          }
          if (cp >= 0xD800 && cp <= 0xDBFF && *i + 6 <= s.size() &&
              s[*i] == '\\' && s[*i + 1] == 'u') {
            uint32_t low = 0;
            bool ok = true;
            for (int k = 0; k < 4; ++k) {
              unsigned d = 0;
              if (!HexVal(s[*i + 2 + k], &d)) {
                ok = false;
                break;
              }
              low = (low << 4) | d;
            }
            if (ok && low >= 0xDC00 && low <= 0xDFFF) {
              *i += 6;
              cp = 0x10000 + (((cp - 0xD800) << 10) | (low - 0xDC00));
            }
          }
          AppendUtf8CodePoint(cp, out);
          break;
        }
        default:
          return false;
      }
    } else {
      out->push_back(c);
    }
  }
  return false;
}

bool ParseUnlockBlob(const std::string& json, std::string* password,
                     bool* auto_unlock) {
  size_t i = 0;
  SkipWs(json, &i);
  if (i >= json.size() || json[i] != '{') {
    return false;
  }
  ++i;
  bool has_password = false;
  bool has_auto = false;
  while (true) {
    SkipWs(json, &i);
    if (i >= json.size()) {
      return false;
    }
    if (json[i] == '}') {
      ++i;
      break;
    }
    std::string key;
    if (!ParseJsonString(json, &i, &key)) {
      return false;
    }
    SkipWs(json, &i);
    if (i >= json.size() || json[i] != ':') {
      return false;
    }
    ++i;
    SkipWs(json, &i);
    if (key == "password") {
      if (!ParseJsonString(json, &i, password)) {
        return false;
      }
      has_password = true;
    } else if (key == "auto") {
      if (json.compare(i, 4, "true") == 0) {
        *auto_unlock = true;
        i += 4;
        has_auto = true;
      } else if (json.compare(i, 5, "false") == 0) {
        *auto_unlock = false;
        i += 5;
        has_auto = true;
      } else {
        return false;
      }
    } else {
      return false;
    }
    SkipWs(json, &i);
    if (i < json.size() && json[i] == ',') {
      ++i;
    } else if (i < json.size() && json[i] == '}') {
      ++i;
      break;
    } else {
      return false;
    }
  }
  return has_password && has_auto;
}

bool TargetForDevice(const flutter::EncodableMap& args, std::wstring* target) {
  auto it = args.find(flutter::EncodableValue("device"));
  if (it == args.end()) {
    return false;
  }
  const auto* device = std::get_if<std::string>(&it->second);
  if (device == nullptr || device->empty()) {
    return false;
  }
  std::wstring wide_device;
  if (!Utf8ToWide(*device, &wide_device)) {
    return false;
  }
  *target = L"rapp/unlock/" + wide_device;
  return true;
}

}  // namespace

UnlockChannel::UnlockChannel(flutter::BinaryMessenger* messenger)
    : channel_(std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          messenger, kChannelName,
          &flutter::StandardMethodCodec::GetInstance())) {
  channel_->SetMethodCallHandler(
      [this](const auto& call, auto result) {
        HandleMethodCall(call, std::move(result));
      });
}

UnlockChannel::~UnlockChannel() {
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
  }
}

void UnlockChannel::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  // Every remembered password (a wipe, a public computer); no arguments.
  if (call.method_name() == "forgetAll") {
    DWORD count = 0;
    PCREDENTIALW* creds = nullptr;
    if (!::CredEnumerateW(L"rapp/unlock/*", 0, &count, &creds)) {
      if (::GetLastError() == ERROR_NOT_FOUND) {
        result->Success();
      } else {
        result->Error("cred_delete", "Failed to list credentials");
      }
      return;
    }
    bool ok = true;
    for (DWORD i = 0; i < count; ++i) {
      if (!::CredDeleteW(creds[i]->TargetName, creds[i]->Type, 0) &&
          ::GetLastError() != ERROR_NOT_FOUND) {
        ok = false;
      }
    }
    ::CredFree(creds);
    if (ok) {
      result->Success();
    } else {
      result->Error("cred_delete", "Failed to delete credential");
    }
    return;
  }

  const auto* args = std::get_if<flutter::EncodableMap>(call.arguments());
  if (args == nullptr) {
    result->Error("invalid_args", "Expected map arguments");
    return;
  }
  std::wstring target;
  if (!TargetForDevice(*args, &target)) {
    result->Error("invalid_args", "Missing device");
    return;
  }

  const std::string& method = call.method_name();
  if (method == "read") {
    PCREDENTIALW cred = nullptr;
    if (!::CredReadW(target.c_str(), CRED_TYPE_GENERIC, 0, &cred)) {
      if (::GetLastError() == ERROR_NOT_FOUND) {
        result->Success();
      } else {
        result->Error("cred_read", "Failed to read credential");
      }
      return;
    }
    std::string blob;
    if (cred->CredentialBlob != nullptr && cred->CredentialBlobSize > 0) {
      blob.assign(reinterpret_cast<const char*>(cred->CredentialBlob),
                  cred->CredentialBlobSize);
    }
    if (cred->CredentialBlob != nullptr && cred->CredentialBlobSize > 0) {
      ::SecureZeroMemory(cred->CredentialBlob, cred->CredentialBlobSize);
    }
    ::CredFree(cred);

    std::string password;
    bool auto_unlock = false;
    const bool parsed = ParseUnlockBlob(blob, &password, &auto_unlock);
    ZeroString(&blob);
    if (!parsed || password.size() > kMaxPasswordBytes) {
      ZeroString(&password);
      result->Error("cred_format", "Invalid stored credential");
      return;
    }
    flutter::EncodableMap out;
    out[flutter::EncodableValue("password")] =
        flutter::EncodableValue(password);
    out[flutter::EncodableValue("auto")] = flutter::EncodableValue(auto_unlock);
    ZeroString(&password);
    result->Success(flutter::EncodableValue(out));
    return;
  }

  if (method == "save") {
    auto pit = args->find(flutter::EncodableValue("password"));
    auto ait = args->find(flutter::EncodableValue("auto"));
    const auto* password =
        pit == args->end() ? nullptr : std::get_if<std::string>(&pit->second);
    const auto* auto_unlock =
        ait == args->end() ? nullptr : std::get_if<bool>(&ait->second);
    if (password == nullptr || auto_unlock == nullptr) {
      result->Error("invalid_args", "Missing password or auto");
      return;
    }
    if (password->size() > kMaxPasswordBytes) {
      result->Error("invalid_args", "Password too long");
      return;
    }
    std::string escaped = JsonEscape(*password);
    std::string blob =
        std::string("{\"password\":\"") + escaped +
        "\",\"auto\":" + (*auto_unlock ? "true" : "false") + "}";
    ZeroString(&escaped);

    CREDENTIALW cred = {};
    cred.Type = CRED_TYPE_GENERIC;
    cred.TargetName = const_cast<LPWSTR>(target.c_str());
    cred.CredentialBlobSize = static_cast<DWORD>(blob.size());
    cred.CredentialBlob = reinterpret_cast<LPBYTE>(&blob[0]);
    cred.Persist = CRED_PERSIST_LOCAL_MACHINE;

    const BOOL ok = ::CredWriteW(&cred, 0);
    ZeroString(&blob);
    if (!ok) {
      result->Error("cred_write", "Failed to save credential");
      return;
    }
    result->Success();
    return;
  }

  if (method == "forget") {
    if (!::CredDeleteW(target.c_str(), CRED_TYPE_GENERIC, 0)) {
      if (::GetLastError() != ERROR_NOT_FOUND) {
        result->Error("cred_delete", "Failed to delete credential");
        return;
      }
    }
    result->Success();
    return;
  }

  result->NotImplemented();
}

}  // namespace rapp
