#ifndef RUNNER_SYSTEM_CHANNEL_H_
#define RUNNER_SYSTEM_CHANNEL_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>

#include <memory>

namespace rapp {

// Implements the `rapp/system` method channel:
//  - `fontSize`: 15.0 * Windows Accessibility TextScaleFactor / 100.0
//  - `visible`: main window IsWindowVisible && !IsIconic (both query and push)
class SystemChannel {
 public:
  SystemChannel(flutter::BinaryMessenger* messenger, HWND hwnd);
  ~SystemChannel();

  SystemChannel(const SystemChannel&) = delete;
  SystemChannel& operator=(const SystemChannel&) = delete;

  // Checks current visibility and notifies Dart when it changes.
  void NotifyVisibility();

 private:
  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  static double ReadFontSize();
  bool IsVisible() const;

  HWND hwnd_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  bool last_visible_ = true;
};

}  // namespace rapp

#endif  // RUNNER_SYSTEM_CHANNEL_H_
