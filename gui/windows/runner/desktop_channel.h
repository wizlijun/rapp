#ifndef RUNNER_DESKTOP_CHANNEL_H_
#define RUNNER_DESKTOP_CHANNEL_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <ole2.h>
#include <windows.h>

#include <memory>
#include <string>
#include <vector>

namespace rapp {

// Implements `rapp/windows`: clipboard_read, clipboard_write, choose_files,
// drop_files (IDropTarget), hide_window, close_window.
class DesktopChannel {
 public:
  DesktopChannel(flutter::BinaryMessenger* messenger, HWND hwnd, bool is_cm);
  ~DesktopChannel();

  DesktopChannel(const DesktopChannel&) = delete;
  DesktopChannel& operator=(const DesktopChannel&) = delete;

  // Called by the IDropTarget implementation when files are dropped.
  void OnDropFiles(const std::vector<std::string>& paths, double x, double y);

 private:
  class DropTarget;

  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  void HandleClipboardRead(
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);
  void HandleClipboardWrite(
      const flutter::EncodableValue* args,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);
  void HandleChooseFiles(
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  HWND hwnd_;
  bool is_cm_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  DropTarget* drop_target_ = nullptr;
  bool drag_registered_ = false;
};

}  // namespace rapp

#endif  // RUNNER_DESKTOP_CHANNEL_H_
