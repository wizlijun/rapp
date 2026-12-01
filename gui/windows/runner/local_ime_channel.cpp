#include "local_ime_channel.h"

#include <flutter/standard_method_codec.h>
#include <imm.h>

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

namespace rapp {

namespace {

constexpr char kLocalImeChannelName[] = "rapp/local-ime";
constexpr WORD kLangEnglish = 0x09;
constexpr WORD kLangChinese = 0x04;
constexpr WPARAM kImcGetConversionMode = 0x0001;
constexpr WPARAM kImcSetConversionMode = 0x0002;
constexpr WPARAM kImcGetOpenStatus = 0x0005;
constexpr WPARAM kImcSetOpenStatus = 0x0006;

std::string FormatHklId(HKL hkl) {
  char buf[32] = {};
  std::snprintf(buf, sizeof(buf), "hkl:%016llx",
                static_cast<unsigned long long>(reinterpret_cast<uintptr_t>(hkl)));
  return std::string(buf);
}

HKL ParseHklId(const std::string& id) {
  if (id.rfind("hkl:", 0) != 0 || id.size() <= 4) {
    return nullptr;
  }
  char* end = nullptr;
  const unsigned long long val = std::strtoull(id.c_str() + 4, &end, 16);
  if (end == nullptr || *end != '\0' || val == 0) {
    return nullptr;
  }
  return reinterpret_cast<HKL>(static_cast<uintptr_t>(val));
}

WORD PrimaryLang(HKL hkl) {
  const WORD lang_id =
      static_cast<WORD>(reinterpret_cast<uintptr_t>(hkl) & 0xFFFFu);
  return static_cast<WORD>(lang_id & 0x03FFu);
}

std::vector<HKL> InstalledHkls() {
  const int count = ::GetKeyboardLayoutList(0, nullptr);
  if (count <= 0) {
    return {};
  }
  std::vector<HKL> list(static_cast<size_t>(count), nullptr);
  const int got = ::GetKeyboardLayoutList(count, list.data());
  if (got <= 0) {
    return {};
  }
  list.resize(static_cast<size_t>(got));
  return list;
}

bool HasHkl(const std::vector<HKL>& list, HKL target) {
  for (HKL h : list) {
    if (h == target) {
      return true;
    }
  }
  return false;
}

HWND TargetImeWindow(HWND hwnd) {
  HWND focused = ::GetFocus();
  if (focused != nullptr && (focused == hwnd || ::IsChild(hwnd, focused))) {
    return focused;
  }
  return hwnd;
}

bool QueryImeChineseActive(HWND hwnd) {
  HWND target = TargetImeWindow(hwnd);
  if (target == nullptr) {
    return false;
  }
  if (HIMC himc = ::ImmGetContext(target)) {
    const BOOL open = ::ImmGetOpenStatus(himc);
    DWORD conv = 0;
    DWORD sent = 0;
    const BOOL got_conv = ::ImmGetConversionStatus(himc, &conv, &sent);
    ::ImmReleaseContext(target, himc);
    if (!open) {
      return false;
    }
    if (got_conv) {
      return (conv & IME_CMODE_NATIVE) != 0;
    }
    return true;
  }
  HWND ime_wnd = ::ImmGetDefaultIMEWnd(target);
  if (ime_wnd == nullptr) {
    return false;
  }
  DWORD_PTR open_res = 0;
  if (::SendMessageTimeoutW(ime_wnd, WM_IME_CONTROL, kImcGetOpenStatus, 0,
                            SMTO_ABORTIFHUNG, 50, &open_res) == 0 ||
      open_res == 0) {
    return false;
  }
  DWORD_PTR conv_res = 0;
  if (::SendMessageTimeoutW(ime_wnd, WM_IME_CONTROL, kImcGetConversionMode, 0,
                            SMTO_ABORTIFHUNG, 50, &conv_res) != 0) {
    return (conv_res & IME_CMODE_NATIVE) != 0;
  }
  return true;
}

void SetImeMode(HWND hwnd, bool chinese) {
  HWND target = TargetImeWindow(hwnd);
  if (target == nullptr) {
    return;
  }
  if (HIMC himc = ::ImmGetContext(target)) {
    ::ImmSetOpenStatus(himc, chinese ? TRUE : FALSE);
    DWORD conv = 0;
    DWORD sent = 0;
    if (::ImmGetConversionStatus(himc, &conv, &sent)) {
      if (chinese) {
        conv |= IME_CMODE_NATIVE;
      } else {
        conv &= ~static_cast<DWORD>(IME_CMODE_NATIVE);
      }
      ::ImmSetConversionStatus(himc, conv, sent);
    }
    ::ImmReleaseContext(target, himc);
  }
  if (HWND ime_wnd = ::ImmGetDefaultIMEWnd(target)) {
    DWORD_PTR ignored = 0;
    ::SendMessageTimeoutW(ime_wnd, WM_IME_CONTROL, kImcSetOpenStatus,
                          chinese ? 1 : 0, SMTO_ABORTIFHUNG, 50, &ignored);
    DWORD_PTR conv = 0;
    if (::SendMessageTimeoutW(ime_wnd, WM_IME_CONTROL, kImcGetConversionMode, 0,
                              SMTO_ABORTIFHUNG, 50, &conv) != 0) {
      if (chinese) {
        conv |= IME_CMODE_NATIVE;
      } else {
        conv &= ~static_cast<DWORD_PTR>(IME_CMODE_NATIVE);
      }
      ::SendMessageTimeoutW(ime_wnd, WM_IME_CONTROL, kImcSetConversionMode,
                            static_cast<LPARAM>(conv), SMTO_ABORTIFHUNG, 50,
                            &ignored);
    }
  }
}

void SwitchLayout(HWND hwnd, HKL hkl) {
  if (hkl == nullptr) {
    return;
  }
  ::ActivateKeyboardLayout(hkl, 0);
  if (hwnd != nullptr) {
    ::PostMessageW(hwnd, WM_INPUTLANGCHANGEREQUEST, 0,
                   reinterpret_cast<LPARAM>(hkl));
  }
}

}  // namespace

LocalImeChannel::LocalImeChannel(flutter::BinaryMessenger* messenger, HWND hwnd)
    : hwnd_(hwnd),
      channel_(std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          messenger, kLocalImeChannelName,
          &flutter::StandardMethodCodec::GetInstance())) {
  channel_->SetMethodCallHandler(
      [this](const auto& call, auto result) {
        HandleMethodCall(call, std::move(result));
      });
}

LocalImeChannel::~LocalImeChannel() {
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
  }
}

void LocalImeChannel::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();
  const DWORD tid =
      hwnd_ != nullptr ? ::GetWindowThreadProcessId(hwnd_, nullptr) : 0;

  if (method == "current") {
    HKL hkl = ::GetKeyboardLayout(tid);
    if (hkl == nullptr) {
      result->Success();
      return;
    }
    const bool primary_en = PrimaryLang(hkl) == kLangEnglish;
    const bool ascii = primary_en || !QueryImeChineseActive(hwnd_);
    flutter::EncodableMap out;
    out[flutter::EncodableValue("id")] =
        flutter::EncodableValue(FormatHklId(hkl));
    out[flutter::EncodableValue("ascii")] = flutter::EncodableValue(ascii);
    result->Success(flutter::EncodableValue(out));
    return;
  }

  if (method == "toChinese") {
    std::string preferred;
    if (const auto* args =
            std::get_if<flutter::EncodableMap>(call.arguments())) {
      auto it = args->find(flutter::EncodableValue("preferred"));
      if (it != args->end()) {
        if (const auto* s = std::get_if<std::string>(&it->second)) {
          preferred = *s;
        }
      }
    }
    const auto hkls = InstalledHkls();
    HKL target = ParseHklId(preferred);
    if (target == nullptr || !HasHkl(hkls, target) ||
        PrimaryLang(target) == kLangEnglish) {
      target = nullptr;
      for (HKL h : hkls) {
        if (PrimaryLang(h) == kLangChinese) {
          target = h;
          break;
        }
      }
    }
    if (target == nullptr) {
      HKL cur = ::GetKeyboardLayout(tid);
      if (cur != nullptr && PrimaryLang(cur) != kLangEnglish) {
        target = cur;
      }
    }
    if (target == nullptr) {
      result->Success();
      return;
    }
    if (::GetKeyboardLayout(tid) != target) {
      SwitchLayout(hwnd_, target);
    }
    SetImeMode(hwnd_, true);
    result->Success(flutter::EncodableValue(FormatHklId(target)));
    return;
  }

  if (method == "toEnglish") {
    const auto hkls = InstalledHkls();
    HKL en_hkl = nullptr;
    for (HKL h : hkls) {
      if (PrimaryLang(h) == kLangEnglish) {
        en_hkl = h;
        break;
      }
    }
    if (en_hkl != nullptr) {
      if (::GetKeyboardLayout(tid) != en_hkl) {
        SwitchLayout(hwnd_, en_hkl);
      }
    } else {
      SetImeMode(hwnd_, false);
    }
    result->Success();
    return;
  }

  result->NotImplemented();
}

}  // namespace rapp
