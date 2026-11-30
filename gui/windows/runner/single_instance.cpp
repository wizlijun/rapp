#include "single_instance.h"

namespace rapp {

namespace {

constexpr wchar_t kMainMutexName[] = L"Local\\com.rapp.gui.main";
constexpr wchar_t kShowMessageName[] = L"com.rapp.gui.show";
constexpr wchar_t kFlutterWindowClass[] = L"FLUTTER_RUNNER_WIN32_WINDOW";
constexpr UINT kSendTimeoutMs = 500;

struct EnumContext {
  UINT message;
  WPARAM wparam;
  DWORD self_pid;
  bool found_true;
};

BOOL CALLBACK EnumMainWindowsProc(HWND hwnd, LPARAM lparam) {
  auto* ctx = reinterpret_cast<EnumContext*>(lparam);
  DWORD pid = 0;
  ::GetWindowThreadProcessId(hwnd, &pid);
  if (pid == 0 || pid == ctx->self_pid) {
    return TRUE;
  }
  wchar_t cls[64] = {};
  if (::GetClassNameW(hwnd, cls, 64) == 0) {
    return TRUE;
  }
  if (::wcscmp(cls, kFlutterWindowClass) != 0) {
    return TRUE;
  }
  DWORD_PTR reply = 0;
  if (::SendMessageTimeoutW(hwnd, ctx->message, ctx->wparam, 0,
                            SMTO_ABORTIFHUNG | SMTO_NORMAL, kSendTimeoutMs,
                            &reply) != 0) {
    if (reply == 1) {
      ctx->found_true = true;
      return FALSE;
    }
  }
  return TRUE;
}

}  // namespace

SingleInstance::SingleInstance()
    : show_message_(::RegisterWindowMessageW(kShowMessageName)) {}

SingleInstance::~SingleInstance() {
  if (mutex_ != nullptr) {
    ::CloseHandle(mutex_);
    mutex_ = nullptr;
  }
}

bool SingleInstance::CheckOrWake(bool is_cm) {
  if (is_cm) {
    HANDLE existing = ::OpenMutexW(SYNCHRONIZE, FALSE, kMainMutexName);
    if (existing == nullptr) {
      return false;
    }
    ::CloseHandle(existing);
    if (show_message_ == 0) {
      return false;
    }
    EnumContext ctx{show_message_, 1, ::GetCurrentProcessId(), false};
    ::EnumWindows(EnumMainWindowsProc, reinterpret_cast<LPARAM>(&ctx));
    return ctx.found_true;
  }

  HANDLE m = ::CreateMutexW(nullptr, FALSE, kMainMutexName);
  if (m == nullptr) {
    // Failed to create mutex; allow startup rather than locking the user out.
    return false;
  }
  if (::GetLastError() == ERROR_ALREADY_EXISTS) {
    ::CloseHandle(m);
    if (show_message_ != 0) {
      ::AllowSetForegroundWindow(ASFW_ANY);
      EnumContext ctx{show_message_, 0, ::GetCurrentProcessId(), false};
      ::EnumWindows(EnumMainWindowsProc, reinterpret_cast<LPARAM>(&ctx));
      if (!ctx.found_true) {
        ::SendMessageTimeoutW(HWND_BROADCAST, show_message_, 0, 0,
                              SMTO_ABORTIFHUNG | SMTO_NORMAL, kSendTimeoutMs,
                              nullptr);
      }
    }
    return true;
  }

  mutex_ = m;
  return false;
}

LRESULT SingleInstance::HandleShowMessage(HWND hwnd, WPARAM wparam) {
  if (wparam == 1) {
    const bool vis = ::IsWindowVisible(hwnd) && !::IsIconic(hwnd);
    return vis ? 1 : 0;
  }
  if (::IsIconic(hwnd)) {
    ::ShowWindow(hwnd, SW_RESTORE);
  } else {
    ::ShowWindow(hwnd, SW_SHOW);
  }
  ::SetForegroundWindow(hwnd);
  return 1;
}

}  // namespace rapp
