#ifndef RUNNER_SINGLE_INSTANCE_H_
#define RUNNER_SINGLE_INSTANCE_H_

#include <windows.h>

namespace rapp {

// Holds the per-session named mutex for the main rApp GUI instance and
// handles cross-process wake / visibility-query messages.
class SingleInstance {
 public:
  SingleInstance();
  ~SingleInstance();

  SingleInstance(const SingleInstance&) = delete;
  SingleInstance& operator=(const SingleInstance&) = delete;

  // Checks single-instance rules before creating any window.
  // Returns true if this process should exit 0 immediately:
  //  - Normal start (!is_cm): if another main instance already holds
  //    Local\com.rapp.gui.main, wakes it and returns true.
  //  - Connection manager (is_cm): does not acquire the mutex; if a main
  //    instance is running AND its main window is currently visible, returns
  //    true so the duplicate --cm exits quietly.
  bool CheckOrWake(bool is_cm);

  // Registered window message id for "com.rapp.gui.show".
  UINT show_message() const { return show_message_; }

  // Handles |show_message_| on the main window.
  // wParam == 1: visibility query -> returns 1 if visible & not iconic, else 0.
  // wParam == 0: wake -> shows/restores and foregrounds |hwnd|, returns 1.
  static LRESULT HandleShowMessage(HWND hwnd, WPARAM wparam);

 private:
  HANDLE mutex_ = nullptr;
  UINT show_message_ = 0;
};

}  // namespace rapp

#endif  // RUNNER_SINGLE_INSTANCE_H_
