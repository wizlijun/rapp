#ifndef RUNNER_LOCAL_IME_CHANNEL_H_
#define RUNNER_LOCAL_IME_CHANNEL_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>

#include <memory>

namespace rapp {

// Implements the `rapp/local-ime` MethodChannel on Windows (`toChinese`, `toEnglish`, `current`),
// matching macOS `LocalImePlugin` for ImeIntent ("writing panel = Chinese, picture = English").
class LocalImeChannel {
 public:
  LocalImeChannel(flutter::BinaryMessenger* messenger, HWND hwnd);
  ~LocalImeChannel();

  LocalImeChannel(const LocalImeChannel&) = delete;
  LocalImeChannel& operator=(const LocalImeChannel&) = delete;

 private:
  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  HWND hwnd_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
};

}  // namespace rapp

#endif  // RUNNER_LOCAL_IME_CHANNEL_H_
