#include "flutter_window.h"

#include <optional>

#include <wtsapi32.h>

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
  dictation_channel_ =
      std::make_unique<rapp::DictationChannel>(messenger, GetHandle());
  local_ime_channel_ =
      std::make_unique<rapp::LocalImeChannel>(messenger, GetHandle());
  sumi_candidates_channel_ =
      std::make_unique<rapp::SumiCandidatesChannel>(messenger, GetHandle());
  // The app lock counts a locked screen as away (WM_WTSSESSION_CHANGE below).
  if (!is_cm_) {
    ::WTSRegisterSessionNotification(GetHandle(), NOTIFY_FOR_THIS_SESSION);
  }

  SetChildContent(flutter_controller_->view()->GetNativeWindow());

  // Clip sibling/child windows so the embedded WebView2 child HWND stays
  // painted above the Flutter view without flickering (canvas plan D, DD1).
  if (HWND main_hwnd = GetHandle()) {
    const LONG_PTR main_style = ::GetWindowLongPtrW(main_hwnd, GWL_STYLE);
    ::SetWindowLongPtrW(main_hwnd, GWL_STYLE, main_style | WS_CLIPCHILDREN);
  }
  if (HWND view_hwnd = flutter_controller_->view()->GetNativeWindow()) {
    const LONG_PTR view_style = ::GetWindowLongPtrW(view_hwnd, GWL_STYLE);
    ::SetWindowLongPtrW(view_hwnd, GWL_STYLE, view_style | WS_CLIPSIBLINGS);
    ::SetWindowPos(view_hwnd, nullptr, 0, 0, 0, 0,
                   SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE |
                       SWP_FRAMECHANGED);
  }
  if (!is_cm_) {
    canvas_channel_ =
        std::make_unique<rapp::CanvasChannel>(messenger, GetHandle());
    reader_channel_ = std::make_unique<rapp::ReaderChannel>(
        messenger, GetHandle(), flutter_controller_->view()->GetNativeWindow());
  }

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
  if (!is_cm_) {
    ::WTSUnRegisterSessionNotification(GetHandle());
  }
  reader_channel_.reset();
  canvas_channel_.reset();
  sumi_candidates_channel_.reset();
  local_ime_channel_.reset();
  dictation_channel_.reset();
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

  if (message == rapp::kWmSumiCandidatesEvent && sumi_candidates_channel_) {
    sumi_candidates_channel_->DrainPipeEvents();
    return 0;
  }
  if (message == WM_TIMER && wparam == rapp::kSumiCandidatesTimerId &&
      sumi_candidates_channel_) {
    sumi_candidates_channel_->SyncEligibility();
    return 0;
  }
  if (message == WM_TIMER && wparam == rapp::kDictationTimerId &&
      dictation_channel_) {
    dictation_channel_->OnTimer();
    return 0;
  }
  if (message == WM_TIMER && wparam == rapp::kCanvasRestoreTimerId &&
      canvas_channel_) {
    canvas_channel_->OnRestoreTimer();
    return 0;
  }
  if (message == WM_TIMER && wparam == rapp::kReaderRestoreTimerId &&
      reader_channel_) {
    reader_channel_->OnRestoreTimer();
    return 0;
  }

  switch (message) {
    case WM_CLOSE:
      if (!is_cm_) {
        if (canvas_channel_) {
          canvas_channel_->SetMainHidden(true);
        }
        if (reader_channel_) {
          reader_channel_->SetMainHidden(true);
        }
        ::ShowWindow(hwnd, SW_HIDE);
        if (system_channel_) {
          system_channel_->NotifyVisibility();
        }
        if (sumi_candidates_channel_) {
          sumi_candidates_channel_->SyncEligibility();
        }
        if (dictation_channel_) {
          dictation_channel_->RefreshFocus();
        }
        return 0;
      }
      break;
    case WM_MOVE:
      if (canvas_channel_) {
        canvas_channel_->ParentMoved();
      }
      if (reader_channel_) {
        reader_channel_->ParentMoved();
      }
      break;
    case WM_SHOWWINDOW:
      if (canvas_channel_) {
        canvas_channel_->SetMainHidden(wparam == FALSE || ::IsIconic(hwnd));
      }
      if (reader_channel_) {
        reader_channel_->SetMainHidden(wparam == FALSE || ::IsIconic(hwnd));
      }
      if (system_channel_) {
        system_channel_->NotifyVisibility();
      }
      if (sumi_candidates_channel_) {
        sumi_candidates_channel_->SyncEligibility();
      }
      if (dictation_channel_) {
        dictation_channel_->RefreshFocus();
      }
      break;
    case WM_SIZE:
      if (canvas_channel_) {
        canvas_channel_->SetMainHidden(wparam == SIZE_MINIMIZED ||
                                       !::IsWindowVisible(hwnd));
      }
      if (reader_channel_) {
        reader_channel_->SetMainHidden(wparam == SIZE_MINIMIZED ||
                                       !::IsWindowVisible(hwnd));
      }
      if (system_channel_) {
        system_channel_->NotifyVisibility();
      }
      if (sumi_candidates_channel_) {
        sumi_candidates_channel_->SyncEligibility();
      }
      if (dictation_channel_) {
        dictation_channel_->RefreshFocus();
      }
      break;
    case WM_ACTIVATE:
      if (reader_channel_) {
        // Before Win32Window gives Flutter's view the focus: the reader that
        // had the keyboard gets it back after that.
        reader_channel_->OnActivate(LOWORD(wparam));
      }
      if (system_channel_) {
        system_channel_->NotifyVisibility();
      }
      if (sumi_candidates_channel_) {
        sumi_candidates_channel_->SyncEligibility();
      }
      if (dictation_channel_) {
        dictation_channel_->RefreshFocus();
      }
      break;
    case WM_WTSSESSION_CHANGE:
      if (system_channel_ && !is_cm_ &&
          (wparam == WTS_SESSION_LOCK || wparam == WTS_SESSION_UNLOCK)) {
        system_channel_->NotifyAway("screen", wparam == WTS_SESSION_LOCK);
      }
      break;
    case WM_POWERBROADCAST:
      if (system_channel_ && !is_cm_ &&
          (wparam == PBT_APMSUSPEND || wparam == PBT_APMRESUMEAUTOMATIC)) {
        system_channel_->NotifyAway("sleep", wparam == PBT_APMSUSPEND);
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
