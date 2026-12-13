#include "system_channel.h"

#include <flutter/standard_method_codec.h>

#include <algorithm>
#include <string>
#include <utility>

namespace rapp {

namespace {

constexpr char kChannelName[] = "rapp/system";
constexpr char kLockChannelName[] = "rapp/system_lock";
constexpr double kBaseFontSize = 15.0;

}  // namespace

SystemChannel::SystemChannel(flutter::BinaryMessenger* messenger, HWND hwnd)
    : hwnd_(hwnd),
      channel_(std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          messenger, kChannelName,
          &flutter::StandardMethodCodec::GetInstance())),
      lock_channel_(std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          messenger, kLockChannelName,
          &flutter::StandardMethodCodec::GetInstance())) {
  last_visible_ = IsVisible();
  channel_->SetMethodCallHandler(
      [this](const auto& call, auto result) {
        HandleMethodCall(call, std::move(result));
      });
}

SystemChannel::~SystemChannel() {
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
  }
}

void SystemChannel::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();
  if (method == "fontSize") {
    result->Success(flutter::EncodableValue(ReadFontSize()));
    return;
  }
  if (method == "visible") {
    result->Success(flutter::EncodableValue(IsVisible()));
    return;
  }
  result->NotImplemented();
}

double SystemChannel::ReadFontSize() {
  DWORD factor = 100;
  DWORD size = sizeof(factor);
  DWORD type = 0;
  HKEY key = nullptr;
  if (::RegOpenKeyExW(HKEY_CURRENT_USER,
                      L"Software\\Microsoft\\Accessibility", 0, KEY_READ,
                      &key) == ERROR_SUCCESS) {
    if (::RegQueryValueExW(key, L"TextScaleFactor", nullptr, &type,
                           reinterpret_cast<LPBYTE>(&factor),
                           &size) != ERROR_SUCCESS ||
        type != REG_DWORD) {
      factor = 100;
    }
    ::RegCloseKey(key);
  }
  const double clamped = std::clamp(static_cast<double>(factor), 50.0, 300.0);
  return kBaseFontSize * (clamped / 100.0);
}

bool SystemChannel::IsVisible() const {
  return hwnd_ != nullptr && ::IsWindowVisible(hwnd_) && !::IsIconic(hwnd_);
}

void SystemChannel::NotifyVisibility() {
  const bool vis = IsVisible();
  if (vis == last_visible_) {
    return;
  }
  last_visible_ = vis;
  if (channel_) {
    channel_->InvokeMethod("visible",
                           std::make_unique<flutter::EncodableValue>(vis));
  }
}

void SystemChannel::NotifyAway(const char* why, bool on) {
  if (!lock_channel_) {
    return;
  }
  flutter::EncodableMap args{
      {flutter::EncodableValue("why"), flutter::EncodableValue(std::string(why))},
      {flutter::EncodableValue("on"), flutter::EncodableValue(on)},
  };
  lock_channel_->InvokeMethod(
      "away", std::make_unique<flutter::EncodableValue>(std::move(args)));
}

}  // namespace rapp
