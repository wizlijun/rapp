#include "flutter_window.h"

#include <optional>

#include "flutter/generated_plugin_registrant.h"
#include "single_instance.h"

FlutterWindow::FlutterWindow(const flutter::DartProject& project, bool is_cm,
                             UINT show_message)
    : project_(project), is_cm_(is_cm), show_message_(show_message) {}

FlutterWindow::~FlutterWindow() {}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  RECT frame = GetClientArea();

  // The size here must match the window dimensions to avoid unnecessary surface
  // creation / destruction in the startup path.
  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  // Ensure that basic setup of the controller was successful.
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());

  auto* messenger = flutter_controller_->engine()->messenger();
  system_channel_ =
      std::make_unique<rapp::SystemChannel>(messenger, GetHandle());
  unlock_channel_ = std::make_unique<rapp::UnlockChannel>(messenger);
  desktop_channel_ =
      std::make_unique<rapp::DesktopChannel>(messenger, GetHandle(), is_cm_);

  SetChildContent(flutter_controller_->view()->GetNativeWindow());

  flutter_controller_->engine()->SetNextFrameCallback([&]() {
    this->Show();
    if (system_channel_) {
      system_channel_->NotifyVisibility();
    }
  });

  // Flutter can complete the first frame before the "show window" callback is
  // registered. The following call ensures a frame is pending to ensure the
  // window is shown. It is a no-op if the first frame hasn't completed yet.
  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::OnDestroy() {
  desktop_channel_.reset();
  unlock_channel_.reset();
  system_channel_.reset();
  if (flutter_controller_) {
    flutter_controller_ = nullptr;
  }

  Win32Window::OnDestroy();
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  if (show_message_ != 0 && message == show_message_ && !is_cm_) {
    const LRESULT res = rapp::SingleInstance::HandleShowMessage(hwnd, wparam);
    if (wparam == 0 && system_channel_) {
      system_channel_->NotifyVisibility();
    }
    return res;
  }

  // Give Flutter, including plugins, an opportunity to handle window messages.
  if (flutter_controller_) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  switch (message) {
    case WM_CLOSE:
      if (!is_cm_) {
        ::ShowWindow(hwnd, SW_HIDE);
        if (system_channel_) {
          system_channel_->NotifyVisibility();
        }
        return 0;
      }
      break;
    case WM_SHOWWINDOW:
    case WM_SIZE:
    case WM_ACTIVATE:
      if (system_channel_) {
        system_channel_->NotifyVisibility();
      }
      break;
    case WM_FONTCHANGE:
      if (flutter_controller_) {
        flutter_controller_->engine()->ReloadSystemFonts();
      }
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
