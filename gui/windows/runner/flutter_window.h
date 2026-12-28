#ifndef RUNNER_FLUTTER_WINDOW_H_
#define RUNNER_FLUTTER_WINDOW_H_

#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>

#include <memory>

#include "canvas_channel.h"
#include "reader_channel.h"
#include "desktop_channel.h"
#include "dictation_channel.h"
#include "local_ime_channel.h"
#include "sumi_candidates_channel.h"
#include "system_channel.h"
#include "unlock_channel.h"
#include "win32_window.h"

// A window that hosts the Flutter view and registers rApp's runner channels.
class FlutterWindow : public Win32Window {
 public:
  // Creates a new FlutterWindow hosting a Flutter view running |project|.
  FlutterWindow(const flutter::DartProject& project, bool is_cm,
                UINT show_message);
  virtual ~FlutterWindow();

 protected:
  // Win32Window:
  bool OnCreate() override;
  void OnDestroy() override;
  LRESULT MessageHandler(HWND window, UINT const message, WPARAM const wparam,
                         LPARAM const lparam) noexcept override;

 private:
  // The project to run.
  flutter::DartProject project_;
  bool is_cm_ = false;
  UINT show_message_ = 0;

  // The Flutter instance hosted by this window.
  std::unique_ptr<flutter::FlutterViewController> flutter_controller_;

  std::unique_ptr<rapp::SystemChannel> system_channel_;
  std::unique_ptr<rapp::UnlockChannel> unlock_channel_;
  std::unique_ptr<rapp::DesktopChannel> desktop_channel_;
  std::unique_ptr<rapp::DictationChannel> dictation_channel_;
  std::unique_ptr<rapp::LocalImeChannel> local_ime_channel_;
  std::unique_ptr<rapp::SumiCandidatesChannel> sumi_candidates_channel_;
  std::unique_ptr<rapp::CanvasChannel> canvas_channel_;
  std::unique_ptr<rapp::ReaderChannel> reader_channel_;
};

#endif  // RUNNER_FLUTTER_WINDOW_H_
