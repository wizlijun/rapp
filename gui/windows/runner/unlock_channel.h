#ifndef RUNNER_UNLOCK_CHANNEL_H_
#define RUNNER_UNLOCK_CHANNEL_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>

#include <memory>

namespace rapp {

// Implements `rapp/unlock` backed by Windows Credential Manager (local machine
// persistence, non-roaming, target `rapp/unlock/<device>`).
class UnlockChannel {
 public:
  explicit UnlockChannel(flutter::BinaryMessenger* messenger);
  ~UnlockChannel();

  UnlockChannel(const UnlockChannel&) = delete;
  UnlockChannel& operator=(const UnlockChannel&) = delete;

 private:
  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
};

}  // namespace rapp

#endif  // RUNNER_UNLOCK_CHANNEL_H_
