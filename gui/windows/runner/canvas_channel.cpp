#include "canvas_channel.h"

#include <dwmapi.h>
#include <flutter/standard_method_codec.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <wrl.h>
#include <wrl/client.h>

#include <WebView2.h>
#include <WebView2EnvironmentOptions.h>

#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <map>
#include <string>
#include <vector>

#include "canvas_rules.h"
#include "resource.h"

namespace rapp {

namespace {

using Microsoft::WRL::Callback;
using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Make;

constexpr char kCanvasChannelName[] = "rapp/canvas";
constexpr wchar_t kHostClassName[] = L"RappCanvasHost";
constexpr wchar_t kDetachedClassName[] = L"RappCanvasWindow";

#ifndef DWMWA_USE_IMMERSIVE_DARK_MODE
#define DWMWA_USE_IMMERSIVE_DARK_MODE 20
#endif

constexpr int64_t kCrashBudgetRefillMs = 30000;

int64_t NowMs() { return static_cast<int64_t>(::GetTickCount64()); }

std::wstring Utf8ToWide(std::string_view utf8) {
  if (utf8.empty()) return {};
  const int needed = ::MultiByteToWideChar(
      CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()), nullptr, 0);
  if (needed <= 0) return {};
  std::wstring out(static_cast<size_t>(needed), L'\0');
  ::MultiByteToWideChar(CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()),
                        out.data(), needed);
  return out;
}

std::string WideToUtf8(const wchar_t* wide) {
  if (wide == nullptr || wide[0] == L'\0') return {};
  const int needed = ::WideCharToMultiByte(CP_UTF8, 0, wide, -1, nullptr, 0,
                                           nullptr, nullptr);
  if (needed <= 1) return {};
  std::string out(static_cast<size_t>(needed - 1), '\0');
  ::WideCharToMultiByte(CP_UTF8, 0, wide, -1, out.data(), needed - 1, nullptr,
                        nullptr);
  return out;
}

std::filesystem::path ResolveCanvasRoot() {
  wchar_t env_buf[MAX_PATH * 4] = {};
  const DWORD env_len =
      ::GetEnvironmentVariableW(L"RAPP_CANVAS_ROOT", env_buf,
                                static_cast<DWORD>(std::size(env_buf)));
  if (env_len > 0 && env_len < std::size(env_buf)) {
    return std::filesystem::path(env_buf);
  }
  wchar_t exe_buf[MAX_PATH * 4] = {};
  const DWORD exe_len = ::GetModuleFileNameW(
      nullptr, exe_buf, static_cast<DWORD>(std::size(exe_buf)));
  if (exe_len == 0 || exe_len >= std::size(exe_buf)) {
    return {};
  }
  return std::filesystem::path(exe_buf).parent_path() / L"data" /
         L"flutter_assets" / L"assets" / L"pages" / L"canvas";
}

std::wstring ResolveUserDataDir() {
  PWSTR local_app_data = nullptr;
  std::filesystem::path base;
  if (SUCCEEDED(::SHGetKnownFolderPath(FOLDERID_LocalAppData, 0, nullptr,
                                       &local_app_data)) &&
      local_app_data != nullptr) {
    base = std::filesystem::path(local_app_data);
    ::CoTaskMemFree(local_app_data);
  } else {
    wchar_t env_buf[MAX_PATH * 4] = {};
    const DWORD len = ::GetEnvironmentVariableW(
        L"LOCALAPPDATA", env_buf, static_cast<DWORD>(std::size(env_buf)));
    if (len > 0 && len < std::size(env_buf)) {
      base = std::filesystem::path(env_buf);
    }
  }
  if (base.empty()) return {};
  return (base / L"rapp" / L"WebView2").wstring();
}

const std::string* ArgString(const flutter::EncodableMap* args,
                             const char* key) {
  if (!args) return nullptr;
  auto it = args->find(flutter::EncodableValue(key));
  if (it == args->end()) return nullptr;
  return std::get_if<std::string>(&it->second);
}

bool ArgInt(const flutter::EncodableMap* args, const char* key, int* out) {
  if (!args || !out) return false;
  auto it = args->find(flutter::EncodableValue(key));
  if (it == args->end()) return false;
  if (const auto* v32 = std::get_if<int32_t>(&it->second)) {
    *out = static_cast<int>(*v32);
    return true;
  }
  if (const auto* v64 = std::get_if<int64_t>(&it->second)) {
    *out = static_cast<int>(*v64);
    return true;
  }
  return false;
}

bool ArgBool(const flutter::EncodableMap* args, const char* key, bool* out) {
  if (!args || !out) return false;
  auto it = args->find(flutter::EncodableValue(key));
  if (it == args->end()) return false;
  if (const auto* b = std::get_if<bool>(&it->second)) {
    *out = *b;
    return true;
  }
  return false;
}

bool ParseHexColor(const std::string& hex, BYTE* r, BYTE* g, BYTE* b) {
  if (hex.size() != 7 || hex[0] != '#') return false;
  auto nibble = [](char c) -> int {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return 10 + (c - 'a');
    if (c >= 'A' && c <= 'F') return 10 + (c - 'A');
    return -1;
  };
  const int r1 = nibble(hex[1]), r2 = nibble(hex[2]);
  const int g1 = nibble(hex[3]), g2 = nibble(hex[4]);
  const int b1 = nibble(hex[5]), b2 = nibble(hex[6]);
  if (r1 < 0 || r2 < 0 || g1 < 0 || g2 < 0 || b1 < 0 || b2 < 0) return false;
  *r = static_cast<BYTE>((r1 << 4) | r2);
  *g = static_cast<BYTE>((g1 << 4) | g2);
  *b = static_cast<BYTE>((b1 << 4) | b2);
  return true;
}

void ApplySystemTitlebarTheme(HWND hwnd) {
  DWORD light_mode = 1;
  DWORD size = sizeof(light_mode);
  if (::RegGetValueW(
          HKEY_CURRENT_USER,
          L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
          L"AppsUseLightTheme", RRF_RT_REG_DWORD, nullptr, &light_mode,
          &size) == ERROR_SUCCESS) {
    const BOOL dark = light_mode == 0 ? TRUE : FALSE;
    ::DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark,
                            sizeof(dark));
  }
}

void BringToFront(HWND hwnd) {
  if (hwnd == nullptr || !::IsWindow(hwnd)) return;
  if (::IsIconic(hwnd)) {
    ::ShowWindow(hwnd, SW_RESTORE);
  } else if (!::IsWindowVisible(hwnd)) {
    ::ShowWindow(hwnd, SW_SHOW);
  }
  ::SetForegroundWindow(hwnd);
}

// Places a detached window of outer size (w, h) to the right of main_hwnd
// inside its monitor work area, or offset by (40, 40) when it does not fit.
RECT PlaceDetachedWindow(HWND main_hwnd, int outer_w, int outer_h) {
  RECT main_rc = {100, 100, 1000, 740};
  if (main_hwnd != nullptr && ::IsWindow(main_hwnd)) {
    ::GetWindowRect(main_hwnd, &main_rc);
  }
  RECT work = {0, 0, 1920, 1080};
  HMONITOR mon =
      ::MonitorFromWindow(main_hwnd, MONITOR_DEFAULTTONEAREST);
  MONITORINFO mi = {};
  mi.cbSize = sizeof(mi);
  if (mon != nullptr && ::GetMonitorInfoW(mon, &mi)) {
    work = mi.rcWork;
  }
  const int work_w = std::max<int>(320, work.right - work.left);
  const int work_h = std::max<int>(240, work.bottom - work.top);
  const int w = std::min(outer_w, work_w);
  const int h = std::min(outer_h, work_h);

  int x = main_rc.right;
  int y = main_rc.top;
  if (x + w > work.right) {
    x = main_rc.left + 40;
    y = main_rc.top + 40;
  }
  x = std::clamp<int>(x, work.left, std::max<int>(work.left, work.right - w));
  y = std::clamp<int>(y, work.top, std::max<int>(work.top, work.bottom - h));
  return RECT{x, y, x + w, y + h};
}

}  // namespace

struct CanvasChannel::Page {
  CanvasChannel* owner = nullptr;
  std::string id;
  bool alive = true;
  bool ready = false;
  int64_t loaded_at_ms = 0;
  int crash_rebuilds = 0;

  HWND host_hwnd = nullptr;
  HWND detached_hwnd = nullptr;

  ComPtr<ICoreWebView2Environment> env;
  ComPtr<ICoreWebView2Controller> controller;
  ComPtr<ICoreWebView2> webview;

  bool has_frame = false;
  int x = 0;
  int y = 0;
  int width = 0;
  int height = 0;
  bool shown = false;
  std::string bg;
  COLORREF bg_color = RGB(24, 24, 27);
  bool has_bg = false;

  rapp::canvas::Taps taps;
  // The window kCanvasHoldTimerId runs on while a hold is open; else null.
  HWND hold_hwnd = nullptr;
};

CanvasChannel::CanvasChannel(flutter::BinaryMessenger* messenger,
                             HWND main_hwnd)
    : main_hwnd_(main_hwnd),
      root_(ResolveCanvasRoot()),
      user_data_dir_(ResolveUserDataDir()),
      alive_(std::make_shared<bool>(true)),
      channel_(std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          messenger, kCanvasChannelName,
          &flutter::StandardMethodCodec::GetInstance())) {
  EnsureWindowClassesRegistered();
  channel_->SetMethodCallHandler(
      [this](const auto& call, auto result) {
        HandleMethodCall(call, std::move(result));
      });
}

CanvasChannel::~CanvasChannel() {
  *alive_ = false;
  if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) {
    ::KillTimer(main_hwnd_, kCanvasRestoreTimerId);
  }
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
  }
  for (auto& kv : pages_) {
    DestroyPage(kv.second);
  }
  pages_.clear();
}

void CanvasChannel::ParentMoved() {
  for (auto& kv : pages_) {
    const auto& page = kv.second;
    if (page && page->detached_hwnd == nullptr && page->controller) {
      page->controller->NotifyParentWindowPositionChanged();
    }
  }
}

void CanvasChannel::SetMainHidden(bool hidden) {
  if (hidden) {
    main_hidden_ = true;
    if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) {
      ::KillTimer(main_hwnd_, kCanvasRestoreTimerId);
    }
    for (auto& kv : pages_) {
      ApplyFrame(kv.second);
    }
    return;
  }
  if (!main_hidden_) return;
  main_hidden_ = false;
  if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) {
    // Wait briefly so Flutter paints its first frame and LockGate can send
    // `frame {shown: false}` if the app locked while minimized/hidden.
    ::SetTimer(main_hwnd_, kCanvasRestoreTimerId, 50, nullptr);
  }
}

void CanvasChannel::OnRestoreTimer() {
  if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) {
    ::KillTimer(main_hwnd_, kCanvasRestoreTimerId);
  }
  if (main_hidden_) return;
  for (auto& kv : pages_) {
    ApplyFrame(kv.second);
  }
}

void CanvasChannel::EnsureWindowClassesRegistered() {
  static bool registered = false;
  if (registered) return;
  HINSTANCE hinst = ::GetModuleHandleW(nullptr);

  WNDCLASSEXW host_wc = {};
  host_wc.cbSize = sizeof(host_wc);
  host_wc.lpfnWndProc = &CanvasChannel::HostWndProc;
  host_wc.hInstance = hinst;
  host_wc.hCursor = ::LoadCursorW(nullptr, IDC_ARROW);
  host_wc.lpszClassName = kHostClassName;
  ::RegisterClassExW(&host_wc);

  WNDCLASSEXW det_wc = {};
  det_wc.cbSize = sizeof(det_wc);
  det_wc.style = CS_HREDRAW | CS_VREDRAW;
  det_wc.lpfnWndProc = &CanvasChannel::DetachedWndProc;
  det_wc.hInstance = hinst;
  det_wc.hIcon = ::LoadIconW(hinst, MAKEINTRESOURCEW(IDI_APP_ICON));
  det_wc.hCursor = ::LoadCursorW(nullptr, IDC_ARROW);
  det_wc.lpszClassName = kDetachedClassName;
  ::RegisterClassExW(&det_wc);

  registered = true;
}

LRESULT CALLBACK CanvasChannel::HostWndProc(HWND hwnd, UINT msg, WPARAM wparam,
                                            LPARAM lparam) noexcept {
  auto* page = reinterpret_cast<Page*>(::GetWindowLongPtrW(hwnd, GWLP_USERDATA));
  switch (msg) {
    case WM_PARENTNOTIFY:
      if (page != nullptr) {
        const UINT child_msg = LOWORD(wparam);
        if (child_msg == WM_LBUTTONDOWN || child_msg == WM_POINTERDOWN) {
          page->taps.down(NowMs());
        }
      }
      break;
    case WM_TIMER:
      if (wparam == kCanvasHoldTimerId) {
        if (page != nullptr && page->owner != nullptr) {
          page->owner->PollHold(page, hwnd);
        } else {
          ::KillTimer(hwnd, kCanvasHoldTimerId);
        }
        return 0;
      }
      break;
    case WM_ERASEBKGND:
      if (page != nullptr && page->has_bg) {
        RECT rc = {};
        ::GetClientRect(hwnd, &rc);
        HBRUSH brush = ::CreateSolidBrush(page->bg_color);
        if (brush != nullptr) {
          ::FillRect(reinterpret_cast<HDC>(wparam), &rc, brush);
          ::DeleteObject(brush);
          return 1;
        }
      }
      break;
    default:
      break;
  }
  return ::DefWindowProcW(hwnd, msg, wparam, lparam);
}

LRESULT CALLBACK CanvasChannel::DetachedWndProc(HWND hwnd, UINT msg,
                                                WPARAM wparam,
                                                LPARAM lparam) noexcept {
  auto* page = reinterpret_cast<Page*>(::GetWindowLongPtrW(hwnd, GWLP_USERDATA));
  switch (msg) {
    case WM_PARENTNOTIFY:
      if (page != nullptr) {
        const UINT child_msg = LOWORD(wparam);
        if (child_msg == WM_LBUTTONDOWN || child_msg == WM_POINTERDOWN) {
          page->taps.down(NowMs());
        }
      }
      break;
    case WM_TIMER:
      if (wparam == kCanvasHoldTimerId) {
        if (page != nullptr && page->owner != nullptr) {
          page->owner->PollHold(page, hwnd);
        } else {
          ::KillTimer(hwnd, kCanvasHoldTimerId);
        }
        return 0;
      }
      break;
    case WM_SIZE:
      if (page != nullptr && page->controller && wparam != SIZE_MINIMIZED) {
        RECT rc = {};
        ::GetClientRect(hwnd, &rc);
        page->controller->put_Bounds(rc);
      }
      return 0;
    case WM_MOVE:
      if (page != nullptr && page->controller) {
        page->controller->NotifyParentWindowPositionChanged();
      }
      return 0;
    case WM_GETMINMAXINFO: {
      auto* mmi = reinterpret_cast<MINMAXINFO*>(lparam);
      if (mmi != nullptr) {
        mmi->ptMinTrackSize.x = 320;
        mmi->ptMinTrackSize.y = 240;
      }
      return 0;
    }
    case WM_CLOSE:
      if (page != nullptr && page->owner != nullptr) {
        page->owner->Tell(page->id, "closed");
      }
      return 0;
    case WM_ERASEBKGND:
      if (page != nullptr && page->has_bg) {
        RECT rc = {};
        ::GetClientRect(hwnd, &rc);
        HBRUSH brush = ::CreateSolidBrush(page->bg_color);
        if (brush != nullptr) {
          ::FillRect(reinterpret_cast<HDC>(wparam), &rc, brush);
          ::DeleteObject(brush);
          return 1;
        }
      }
      break;
    case WM_DWMCOLORIZATIONCOLORCHANGED:
      ApplySystemTitlebarTheme(hwnd);
      return 0;
    default:
      break;
  }
  return ::DefWindowProcW(hwnd, msg, wparam, lparam);
}

void CanvasChannel::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();
  const auto* args = std::get_if<flutter::EncodableMap>(call.arguments());
  const std::string* id_ptr = ArgString(args, "id");
  const std::string id = id_ptr ? *id_ptr : std::string();

  auto find_page = [&]() -> std::shared_ptr<Page> {
    auto it = pages_.find(id);
    return it == pages_.end() ? nullptr : it->second;
  };

  if (method == "create") {
    HandleCreate(id);
    result->Success();
    return;
  }
  if (method == "frame") {
    HandleFrame(find_page(), args);
    result->Success();
    return;
  }
  if (method == "set" || method == "patch" || method == "theme" ||
      method == "fit" || method == "select") {
    HandleScript(find_page(), method, args);
    result->Success();
    return;
  }
  if (method == "detach") {
    const std::string* title = ArgString(args, "title");
    HandleDetach(find_page(), title ? *title : std::string());
    result->Success();
    return;
  }
  if (method == "attach") {
    HandleAttach(find_page());
    result->Success();
    return;
  }
  if (method == "raise") {
    HandleRaise(find_page());
    result->Success();
    return;
  }
  if (method == "showMain") {
    HandleShowMain();
    result->Success();
    return;
  }
  if (method == "close") {
    HandleClose(id);
    result->Success();
    return;
  }

  result->NotImplemented();
}

void CanvasChannel::HandleCreate(const std::string& id) {
  if (id.empty() || pages_.count(id) > 0) return;

  LPWSTR version = nullptr;
  const HRESULT ver_hr =
      ::GetAvailableCoreWebView2BrowserVersionString(nullptr, &version);
  const bool has_runtime =
      SUCCEEDED(ver_hr) && version != nullptr && version[0] != L'\0';
  if (version != nullptr) {
    ::CoTaskMemFree(version);
  }
  if (!has_runtime) {
    const std::string why = "runtime";
    Tell(id, "failed", nullptr, &why);
    return;
  }

  auto page = std::make_shared<Page>();
  page->owner = this;
  page->id = id;
  page->host_hwnd = ::CreateWindowExW(
      0, kHostClassName, L"",
      WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
      0, 0, 0, 0, main_hwnd_, nullptr, ::GetModuleHandleW(nullptr), nullptr);
  if (page->host_hwnd == nullptr) {
    Tell(id, "failed");
    return;
  }
  ::SetWindowLongPtrW(page->host_hwnd, GWLP_USERDATA,
                      reinterpret_cast<LONG_PTR>(page.get()));
  ::SetWindowPos(page->host_hwnd, HWND_TOP, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);

  pages_[id] = page;
  StartWebView(page);
}

void CanvasChannel::StartWebView(const std::shared_ptr<Page>& page) {
  auto options = Make<CoreWebView2EnvironmentOptions>();
  if (!options) {
    Tell(page->id, "failed");
    return;
  }

  // Media plays as the page asks, sound too, without a click first. WebView2
  // lets a muted video play on its own already (Chromium's autoplay policy);
  // this makes it the same as the other platforms. Every page of the canvas
  // takes the same options, as WebView2 wants for one user data folder.
  if (FAILED(options->put_AdditionalBrowserArguments(
          L"--autoplay-policy=no-user-gesture-required"))) {
    Tell(page->id, "failed");
    return;
  }

  ComPtr<ICoreWebView2EnvironmentOptions4> options4;
  if (FAILED(options.As(&options4)) || !options4) {
    Tell(page->id, "failed");
    return;
  }

  auto app_scheme = Make<CoreWebView2CustomSchemeRegistration>(L"rapp-app");
  auto do_scheme = Make<CoreWebView2CustomSchemeRegistration>(L"rapp-do");
  if (!app_scheme || !do_scheme) {
    Tell(page->id, "failed");
    return;
  }
  app_scheme->put_TreatAsSecure(TRUE);
  app_scheme->put_HasAuthorityComponent(TRUE);
  const wchar_t* allowed_origins[] = {L"rapp-app://canvas"};
  app_scheme->SetAllowedOrigins(1, allowed_origins);

  do_scheme->put_TreatAsSecure(FALSE);
  do_scheme->put_HasAuthorityComponent(FALSE);

  ICoreWebView2CustomSchemeRegistration* regs[] = {app_scheme.Get(),
                                                   do_scheme.Get()};
  if (FAILED(options4->SetCustomSchemeRegistrations(2, regs))) {
    Tell(page->id, "failed");
    return;
  }

  std::weak_ptr<Page> weak_page = page;
  std::shared_ptr<bool> channel_alive = alive_;
  const wchar_t* data_dir =
      user_data_dir_.empty() ? nullptr : user_data_dir_.c_str();

  const HRESULT hr = ::CreateCoreWebView2EnvironmentWithOptions(
      nullptr, data_dir, options.Get(),
      Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>(
          [this, weak_page, channel_alive](
              HRESULT env_hr, ICoreWebView2Environment* env) -> HRESULT {
            if (!*channel_alive) return S_OK;
            auto p = weak_page.lock();
            if (!p || !p->alive) return S_OK;
            if (FAILED(env_hr) || env == nullptr) {
              Tell(p->id, "failed");
              return S_OK;
            }
            p->env = env;
            HWND target_hwnd =
                p->detached_hwnd != nullptr ? p->detached_hwnd : p->host_hwnd;
            const HRESULT ctrl_hr = env->CreateCoreWebView2Controller(
                target_hwnd,
                Callback<
                    ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
                    [this, weak_page, channel_alive](
                        HRESULT hr2,
                        ICoreWebView2Controller* controller) -> HRESULT {
                      if (!*channel_alive) {
                        if (controller) controller->Close();
                        return S_OK;
                      }
                      auto p2 = weak_page.lock();
                      if (!p2 || !p2->alive) {
                        if (controller) controller->Close();
                        return S_OK;
                      }
                      if (FAILED(hr2) || controller == nullptr) {
                        Tell(p2->id, "failed");
                        return S_OK;
                      }
                      ComPtr<ICoreWebView2> webview;
                      if (FAILED(controller->get_CoreWebView2(&webview)) ||
                          !webview) {
                        controller->Close();
                        Tell(p2->id, "failed");
                        return S_OK;
                      }
                      p2->controller = controller;
                      p2->webview = webview;

                      // Lock down WebView2 settings (plan D Task 5).
                      ComPtr<ICoreWebView2Settings> settings;
                      if (SUCCEEDED(webview->get_Settings(&settings)) &&
                          settings) {
                        settings->put_IsWebMessageEnabled(FALSE);
                        settings->put_AreHostObjectsAllowed(FALSE);
                        settings->put_AreDevToolsEnabled(FALSE);
                        settings->put_AreDefaultContextMenusEnabled(FALSE);
                        settings->put_IsStatusBarEnabled(FALSE);
                        settings->put_IsZoomControlEnabled(FALSE);
                        ComPtr<ICoreWebView2Settings3> s3;
                        if (SUCCEEDED(settings.As(&s3)) && s3) {
                          s3->put_AreBrowserAcceleratorKeysEnabled(FALSE);
                        }
                        ComPtr<ICoreWebView2Settings4> s4;
                        if (SUCCEEDED(settings.As(&s4)) && s4) {
                          s4->put_IsPasswordAutosaveEnabled(FALSE);
                          s4->put_IsGeneralAutofillEnabled(FALSE);
                        }
                        ComPtr<ICoreWebView2Settings5> s5;
                        if (SUCCEEDED(settings.As(&s5)) && s5) {
                          s5->put_IsPinchZoomEnabled(FALSE);
                        }
                        ComPtr<ICoreWebView2Settings6> s6;
                        if (SUCCEEDED(settings.As(&s6)) && s6) {
                          s6->put_IsSwipeNavigationEnabled(FALSE);
                        }
                      }

                      // Serve bundled canvas files under rapp-app://canvas/*;
                      // refuse everything else with 404 (DD3, DD4).
                      webview->AddWebResourceRequestedFilter(
                          L"*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
                      EventRegistrationToken res_tok = {};
                      webview->add_WebResourceRequested(
                          Callback<ICoreWebView2WebResourceRequestedEventHandler>(
                              [this, weak_page, channel_alive](
                                  ICoreWebView2*,
                                  ICoreWebView2WebResourceRequestedEventArgs*
                                      args) -> HRESULT {
                                if (!*channel_alive || !args) return S_OK;
                                auto p3 = weak_page.lock();
                                if (!p3 || !p3->alive || !p3->env) return S_OK;
                                ComPtr<ICoreWebView2WebResourceRequest> req;
                                if (FAILED(args->get_Request(&req)) || !req) {
                                  return S_OK;
                                }
                                LPWSTR uri_w = nullptr;
                                if (FAILED(req->get_Uri(&uri_w)) || !uri_w) {
                                  return S_OK;
                                }
                                const std::string uri = WideToUtf8(uri_w);
                                ::CoTaskMemFree(uri_w);

                                ComPtr<ICoreWebView2WebResourceResponse> resp;
                                const auto f =
                                    rapp::canvas::file(uri, root_);
                                if (f) {
                                  ComPtr<IStream> stream;
                                  const HRESULT sh_hr =
                                      ::SHCreateStreamOnFileEx(
                                          f->c_str(),
                                          STGM_READ | STGM_SHARE_DENY_WRITE,
                                          FILE_ATTRIBUTE_NORMAL, FALSE,
                                          nullptr, &stream);
                                  if (SUCCEEDED(sh_hr) && stream) {
                                    const std::wstring headers =
                                        L"Content-Type: " +
                                        Utf8ToWide(rapp::canvas::mime(*f));
                                    if (SUCCEEDED(
                                            p3->env->CreateWebResourceResponse(
                                                stream.Get(), 200, L"OK",
                                                headers.c_str(), &resp)) &&
                                        resp) {
                                      args->put_Response(resp.Get());
                                      return S_OK;
                                    }
                                  }
                                }
                                if (SUCCEEDED(
                                        p3->env->CreateWebResourceResponse(
                                            nullptr, 404, L"Not Found", L"",
                                            &resp)) &&
                                    resp) {
                                  args->put_Response(resp.Get());
                                }
                                return S_OK;
                              })
                              .Get(),
                          &res_tok);

                      // Note Return / Space presses inside WebView2 for keyboard
                      // activation (C18), without consuming the key.
                      EventRegistrationToken accel_tok = {};
                      controller->add_AcceleratorKeyPressed(
                          Callback<
                              ICoreWebView2AcceleratorKeyPressedEventHandler>(
                              [weak_page, channel_alive](
                                  ICoreWebView2Controller*,
                                  ICoreWebView2AcceleratorKeyPressedEventArgs*
                                      args) -> HRESULT {
                                if (!*channel_alive || !args) return S_OK;
                                auto p3 = weak_page.lock();
                                if (!p3 || !p3->alive) return S_OK;
                                COREWEBVIEW2_KEY_EVENT_KIND kind =
                                    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                                UINT vk = 0;
                                if (SUCCEEDED(args->get_KeyEventKind(&kind)) &&
                                    kind ==
                                        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN &&
                                    SUCCEEDED(args->get_VirtualKey(&vk)) &&
                                    (vk == VK_RETURN || vk == VK_SPACE)) {
                                  p3->taps.key(NowMs());
                                }
                                return S_OK;
                              })
                              .Get(),
                          &accel_tok);

                      // Restrict main-frame navigations to kPage,
                      // user-initiated rapp-do:open / rapp-do:place (DD5, Task 6)
                      // and rapp-do:hold while the left button is down on the
                      // page (round-table spec §13). A touch (WM_POINTERDOWN)
                      // never reads as the button down, so it is over before the
                      // page asks: on Windows a hold comes from the mouse only,
                      // and a touch gets the tap (open). Narrator activates by
                      // an accessibility action, no press: no hold either.
                      // Note: WebView2 reports IsUserInitiated=TRUE even for
                      // script-triggered navigations from ExecuteScript, so
                      // rely on real WM_PARENTNOTIFY / keyboard taps.
                      EventRegistrationToken nav_tok = {};
                      webview->add_NavigationStarting(
                          Callback<ICoreWebView2NavigationStartingEventHandler>(
                              [this, weak_page, channel_alive](
                                  ICoreWebView2*,
                                  ICoreWebView2NavigationStartingEventArgs*
                                      args) -> HRESULT {
                                if (!*channel_alive || !args) return S_OK;
                                auto p3 = weak_page.lock();
                                if (!p3 || !p3->alive) {
                                  args->put_Cancel(TRUE);
                                  return S_OK;
                                }
                                LPWSTR uri_w = nullptr;
                                if (FAILED(args->get_Uri(&uri_w)) || !uri_w) {
                                  args->put_Cancel(TRUE);
                                  return S_OK;
                                }
                                const std::string uri = WideToUtf8(uri_w);
                                ::CoTaskMemFree(uri_w);

                                const int64_t now = NowMs();
                                const bool lbutton_down =
                                    (::GetAsyncKeyState(VK_LBUTTON) & 0x8000) !=
                                    0;
                                if (p3->taps.lift_if_released(lbutton_down,
                                                              now)) {
                                  // A hold's press ended before the timer saw it.
                                  EndHold(p3.get());
                                }
                                const bool tapped = p3->taps.just_now(now);
                                const bool holding = p3->taps.holding(now);

                                switch (rapp::canvas::decide(uri, true, tapped,
                                                             holding)) {
                                  case rapp::canvas::Nav::allow:
                                    break;
                                  case rapp::canvas::Nav::cancel:
                                    args->put_Cancel(TRUE);
                                    break;
                                  case rapp::canvas::Nav::act:
                                    args->put_Cancel(TRUE);
                                    if (rapp::canvas::action(uri) == "hold") {
                                      p3->taps.took_hold();
                                      Tell(p3->id, "do", &uri);
                                      // After the hold is told: a timer that
                                      // cannot start cancels it at once.
                                      WatchHold(p3.get());
                                    } else {
                                      Tell(p3->id, "do", &uri);
                                    }
                                    break;
                                }
                                return S_OK;
                              })
                              .Get(),
                          &nav_tok);

                      // Sub-frames never navigate.
                      EventRegistrationToken frame_tok = {};
                      webview->add_FrameNavigationStarting(
                          Callback<ICoreWebView2NavigationStartingEventHandler>(
                              [](ICoreWebView2*,
                                 ICoreWebView2NavigationStartingEventArgs*
                                     args) -> HRESULT {
                                if (args) args->put_Cancel(TRUE);
                                return S_OK;
                              })
                              .Get(),
                          &frame_tok);

                      // Never open new windows.
                      EventRegistrationToken new_win_tok = {};
                      webview->add_NewWindowRequested(
                          Callback<ICoreWebView2NewWindowRequestedEventHandler>(
                              [](ICoreWebView2*,
                                 ICoreWebView2NewWindowRequestedEventArgs*
                                     args) -> HRESULT {
                                if (args) args->put_Handled(TRUE);
                                return S_OK;
                              })
                              .Get(),
                          &new_win_tok);

                      // Never hand custom or external schemes to the OS.
                      ComPtr<ICoreWebView2_18> wv18;
                      if (SUCCEEDED(webview.As(&wv18)) && wv18) {
                        EventRegistrationToken ext_tok = {};
                        wv18->add_LaunchingExternalUriScheme(
                            Callback<
                                ICoreWebView2LaunchingExternalUriSchemeEventHandler>(
                                [](ICoreWebView2*,
                                   ICoreWebView2LaunchingExternalUriSchemeEventArgs*
                                       args) -> HRESULT {
                                  if (args) args->put_Cancel(TRUE);
                                  return S_OK;
                                })
                                .Get(),
                            &ext_tok);
                      }

                      // Notify Dart once the canvas page finishes loading.
                      EventRegistrationToken done_tok = {};
                      webview->add_NavigationCompleted(
                          Callback<
                              ICoreWebView2NavigationCompletedEventHandler>(
                              [this, weak_page, channel_alive](
                                  ICoreWebView2* sender,
                                  ICoreWebView2NavigationCompletedEventArgs*
                                      args) -> HRESULT {
                                if (!*channel_alive || !sender || !args) {
                                  return S_OK;
                                }
                                auto p3 = weak_page.lock();
                                if (!p3 || !p3->alive) return S_OK;
                                BOOL ok = FALSE;
                                args->get_IsSuccess(&ok);
                                LPWSTR src_w = nullptr;
                                if (FAILED(sender->get_Source(&src_w)) ||
                                    !src_w) {
                                  return S_OK;
                                }
                                const std::string src = WideToUtf8(src_w);
                                ::CoTaskMemFree(src_w);
                                if (ok == TRUE && rapp::canvas::is_page(src)) {
                                  p3->ready = true;
                                  p3->loaded_at_ms = NowMs();
                                  Tell(p3->id, "ready");
                                }
                                return S_OK;
                              })
                              .Get(),
                          &done_tok);

                      // Crash recovery: rebuild/reload once per 30 s window,
                      // then report failed.
                      EventRegistrationToken fail_tok = {};
                      webview->add_ProcessFailed(
                          Callback<ICoreWebView2ProcessFailedEventHandler>(
                              [this, weak_page, channel_alive](
                                  ICoreWebView2*,
                                  ICoreWebView2ProcessFailedEventArgs* args)
                                  -> HRESULT {
                                if (!*channel_alive || !args) return S_OK;
                                auto p3 = weak_page.lock();
                                if (!p3 || !p3->alive) return S_OK;
                                CancelHold(p3.get());
                                COREWEBVIEW2_PROCESS_FAILED_KIND kind =
                                    COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
                                args->get_ProcessFailedKind(&kind);
                                if (p3->loaded_at_ms > 0 &&
                                    NowMs() - p3->loaded_at_ms >=
                                        kCrashBudgetRefillMs) {
                                  p3->crash_rebuilds = 0;
                                }
                                if (kind ==
                                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED) {
                                  p3->ready = false;
                                  p3->controller.Reset();
                                  p3->webview.Reset();
                                  p3->env.Reset();
                                  if (p3->crash_rebuilds == 0) {
                                    p3->crash_rebuilds = 1;
                                    StartWebView(p3);
                                  } else {
                                    Tell(p3->id, "failed");
                                  }
                                } else if (
                                    kind ==
                                        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED ||
                                    kind ==
                                        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE ||
                                    kind ==
                                        COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED) {
                                  p3->ready = false;
                                  if (p3->crash_rebuilds == 0 && p3->webview) {
                                    p3->crash_rebuilds = 1;
                                    p3->webview->Reload();
                                  } else {
                                    Tell(p3->id, "failed");
                                  }
                                }
                                return S_OK;
                              })
                              .Get(),
                          &fail_tok);

                      ApplyBackground(p2);
                      if (p2->detached_hwnd != nullptr) {
                        RECT rc = {};
                        ::GetClientRect(p2->detached_hwnd, &rc);
                        p2->controller->put_Bounds(rc);
                        p2->controller->put_IsVisible(TRUE);
                      } else {
                        ApplyFrame(p2);
                      }

                      const std::wstring page_url =
                          Utf8ToWide(rapp::canvas::kPage);
                      p2->webview->Navigate(page_url.c_str());
                      return S_OK;
                    })
                    .Get());
            if (FAILED(ctrl_hr)) {
              Tell(p->id, "failed");
            }
            return S_OK;
          })
          .Get());

  if (FAILED(hr)) {
    Tell(page->id, "failed");
  }
}

void CanvasChannel::ApplyBackground(const std::shared_ptr<Page>& page) {
  if (!page || !page->has_bg) return;
  if (page->controller) {
    ComPtr<ICoreWebView2Controller2> ctrl2;
    if (SUCCEEDED(page->controller.As(&ctrl2)) && ctrl2) {
      COREWEBVIEW2_COLOR color = {255, GetRValue(page->bg_color),
                                  GetGValue(page->bg_color),
                                  GetBValue(page->bg_color)};
      ctrl2->put_DefaultBackgroundColor(color);
    }
  }
}

void CanvasChannel::ApplyFrame(const std::shared_ptr<Page>& page) {
  if (!page || page->detached_hwnd != nullptr || page->host_hwnd == nullptr) {
    return;
  }
  const bool visible = !main_hidden_ && page->has_frame && page->shown &&
                       page->width >= 1 && page->height >= 1;
  if (visible) {
    ::SetWindowPos(page->host_hwnd, HWND_TOP, page->x, page->y, page->width,
                   page->height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if (page->controller) {
      page->controller->put_Bounds(RECT{0, 0, page->width, page->height});
      page->controller->put_IsVisible(TRUE);
    }
  } else {
    CancelHold(page.get());
    ::ShowWindow(page->host_hwnd, SW_HIDE);
    if (page->controller) {
      page->controller->put_IsVisible(FALSE);
    }
  }
}

void CanvasChannel::HandleFrame(const std::shared_ptr<Page>& page,
                                const flutter::EncodableMap* args) {
  if (!page || !args) return;
  int x = page->x, y = page->y, w = page->width, h = page->height;
  bool shown = page->shown;
  ArgInt(args, "x", &x);
  ArgInt(args, "y", &y);
  ArgInt(args, "width", &w);
  ArgInt(args, "height", &h);
  ArgBool(args, "shown", &shown);

  page->has_frame = true;
  page->x = x;
  page->y = y;
  page->width = std::max(0, w);
  page->height = std::max(0, h);
  page->shown = shown;

  if (const std::string* bg = ArgString(args, "bg")) {
    if (*bg != page->bg) {
      BYTE r = 0, g = 0, b = 0;
      if (ParseHexColor(*bg, &r, &g, &b)) {
        page->bg = *bg;
        page->bg_color = RGB(r, g, b);
        page->has_bg = true;
        ApplyBackground(page);
      }
    }
  }

  // Frames arriving while detached (including the CanvasHole dispose frame)
  // are stored but ignored until re-attached.
  if (page->detached_hwnd != nullptr) return;
  ApplyFrame(page);
}

void CanvasChannel::HandleScript(const std::shared_ptr<Page>& page,
                                 const std::string& method,
                                 const flutter::EncodableMap* args) {
  if (!page || !page->ready || !page->webview) return;
  std::map<std::string, std::string> kv;
  for (const char* key : {"scene", "opts", "patch", "theme", "node"}) {
    if (const std::string* v = ArgString(args, key)) {
      kv.emplace(key, *v);
    }
  }
  const std::string js = rapp::canvas::script(method, kv);
  if (js.empty()) return;
  const std::wstring wide_js = Utf8ToWide(js);
  page->webview->ExecuteScript(wide_js.c_str(), nullptr);
}

void CanvasChannel::HandleDetach(const std::shared_ptr<Page>& page,
                                 const std::string& title) {
  if (!page) return;
  CancelHold(page.get());
  const std::wstring caption =
      title.empty() ? std::wstring(L"rApp") : Utf8ToWide(title);
  if (page->detached_hwnd != nullptr && ::IsWindow(page->detached_hwnd)) {
    ::SetWindowTextW(page->detached_hwnd, caption.c_str());
    BringToFront(page->detached_hwnd);
    return;
  }

  int client_w = 900;
  int client_h = 640;
  RECT host_rc = {};
  if (page->host_hwnd != nullptr && ::GetClientRect(page->host_hwnd, &host_rc) &&
      (host_rc.right - host_rc.left) >= 1 &&
      (host_rc.bottom - host_rc.top) >= 1) {
    client_w = host_rc.right - host_rc.left;
    client_h = host_rc.bottom - host_rc.top;
  } else if (page->has_frame && page->width >= 1 && page->height >= 1) {
    client_w = page->width;
    client_h = page->height;
  }

  const DWORD style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
  RECT outer = {0, 0, client_w, client_h};
  ::AdjustWindowRectEx(&outer, style, FALSE, 0);
  const RECT placed = PlaceDetachedWindow(main_hwnd_, outer.right - outer.left,
                                          outer.bottom - outer.top);

  HWND win = ::CreateWindowExW(
      0, kDetachedClassName, caption.c_str(), style, placed.left, placed.top,
      placed.right - placed.left, placed.bottom - placed.top, nullptr, nullptr,
      ::GetModuleHandleW(nullptr), nullptr);
  if (win == nullptr) return;

  ::SetWindowLongPtrW(win, GWLP_USERDATA,
                      reinterpret_cast<LONG_PTR>(page.get()));
  ApplySystemTitlebarTheme(win);
  page->detached_hwnd = win;

  if (page->host_hwnd != nullptr) {
    ::ShowWindow(page->host_hwnd, SW_HIDE);
  }
  if (page->controller) {
    page->controller->put_ParentWindow(win);
    RECT client_rc = {};
    ::GetClientRect(win, &client_rc);
    page->controller->put_Bounds(client_rc);
    page->controller->put_IsVisible(TRUE);
  }

  ::ShowWindow(win, SW_SHOWNORMAL);
  ::SetForegroundWindow(win);
  Tell(page->id, "detached");
}

void CanvasChannel::HandleAttach(const std::shared_ptr<Page>& page) {
  if (!page || page->detached_hwnd == nullptr) return;
  CancelHold(page.get());
  HWND win = page->detached_hwnd;
  page->detached_hwnd = nullptr;

  if (page->controller && page->host_hwnd != nullptr) {
    page->controller->put_ParentWindow(page->host_hwnd);
    page->controller->put_IsVisible(FALSE);
  }
  if (page->host_hwnd != nullptr) {
    ::ShowWindow(page->host_hwnd, SW_HIDE);
  }
  if (::IsWindow(win)) {
    ::SetWindowLongPtrW(win, GWLP_USERDATA, 0);
    ::DestroyWindow(win);
  }

  BringToFront(main_hwnd_);
  Tell(page->id, "attached");
}

void CanvasChannel::HandleRaise(const std::shared_ptr<Page>& page) {
  if (page && page->detached_hwnd != nullptr) {
    BringToFront(page->detached_hwnd);
  } else {
    BringToFront(main_hwnd_);
  }
}

void CanvasChannel::HandleShowMain() { BringToFront(main_hwnd_); }

void CanvasChannel::HandleClose(const std::string& id) {
  auto it = pages_.find(id);
  if (it == pages_.end()) return;
  auto page = it->second;
  pages_.erase(it);
  DestroyPage(page);
}

void CanvasChannel::DestroyPage(const std::shared_ptr<Page>& page) {
  if (!page) return;
  // Dart closed it: nothing more is told, the timer only stops.
  page->taps.cancel();
  if (page->hold_hwnd != nullptr && ::IsWindow(page->hold_hwnd)) {
    ::KillTimer(page->hold_hwnd, kCanvasHoldTimerId);
  }
  page->hold_hwnd = nullptr;
  page->alive = false;
  page->ready = false;
  if (page->controller) {
    page->controller->Close();
    page->controller.Reset();
  }
  page->webview.Reset();
  page->env.Reset();
  if (page->detached_hwnd != nullptr) {
    HWND win = page->detached_hwnd;
    page->detached_hwnd = nullptr;
    if (::IsWindow(win)) {
      ::SetWindowLongPtrW(win, GWLP_USERDATA, 0);
      ::DestroyWindow(win);
    }
  }
  if (page->host_hwnd != nullptr) {
    HWND host = page->host_hwnd;
    page->host_hwnd = nullptr;
    if (::IsWindow(host)) {
      ::SetWindowLongPtrW(host, GWLP_USERDATA, 0);
      ::DestroyWindow(host);
    }
  }
}

void CanvasChannel::Tell(const std::string& id, const std::string& what,
                         const std::string* url, const std::string* why) {
  if (!*alive_ || !channel_) return;
  flutter::EncodableMap args;
  args[flutter::EncodableValue("id")] = flutter::EncodableValue(id);
  args[flutter::EncodableValue("what")] = flutter::EncodableValue(what);
  if (url != nullptr) {
    args[flutter::EncodableValue("url")] = flutter::EncodableValue(*url);
  }
  if (why != nullptr) {
    args[flutter::EncodableValue("why")] = flutter::EncodableValue(*why);
  }
  channel_->InvokeMethod(
      "event", std::make_unique<flutter::EncodableValue>(std::move(args)));
}

void CanvasChannel::TellUp(const std::string& id, bool cancelled, bool has_xy,
                           double x, double y) {
  if (!*alive_ || !channel_) return;
  flutter::EncodableMap args;
  args[flutter::EncodableValue("id")] = flutter::EncodableValue(id);
  args[flutter::EncodableValue("what")] = flutter::EncodableValue("up");
  if (cancelled) {
    args[flutter::EncodableValue("cancel")] = flutter::EncodableValue(true);
  } else if (has_xy) {
    args[flutter::EncodableValue("x")] = flutter::EncodableValue(x);
    args[flutter::EncodableValue("y")] = flutter::EncodableValue(y);
  }
  channel_->InvokeMethod(
      "event", std::make_unique<flutter::EncodableValue>(std::move(args)));
}

void CanvasChannel::WatchHold(Page* page) {
  if (page == nullptr) return;
  HWND hwnd = page->detached_hwnd != nullptr ? page->detached_hwnd
                                             : page->host_hwnd;
  if (page->hold_hwnd != nullptr && page->hold_hwnd != hwnd &&
      ::IsWindow(page->hold_hwnd)) {
    ::KillTimer(page->hold_hwnd, kCanvasHoldTimerId);
  }
  page->hold_hwnd = nullptr;
  if (hwnd == nullptr || !::IsWindow(hwnd) ||
      ::SetTimer(hwnd, kCanvasHoldTimerId, 16, nullptr) == 0) {
    // No way to see the release: the hold is cancelled at once.
    CancelHold(page);
    return;
  }
  page->hold_hwnd = hwnd;
}

void CanvasChannel::PollHold(Page* page, HWND hwnd) {
  if (page == nullptr || !page->taps.hold_taken() || page->hold_hwnd != hwnd) {
    ::KillTimer(hwnd, kCanvasHoldTimerId);
    if (page != nullptr && page->hold_hwnd == hwnd) page->hold_hwnd = nullptr;
    return;
  }
  const bool down = (::GetAsyncKeyState(VK_LBUTTON) & 0x8000) != 0;
  if (page->taps.lift_if_released(down, NowMs())) EndHold(page);
}

void CanvasChannel::EndHold(Page* page) {
  if (page == nullptr) return;
  HWND hwnd = page->hold_hwnd;
  page->hold_hwnd = nullptr;
  bool has_xy = false;
  double x = 0, y = 0;
  if (hwnd != nullptr && ::IsWindow(hwnd)) {
    ::KillTimer(hwnd, kCanvasHoldTimerId);
    // The web view fills this window's client area (put_Bounds from 0, 0):
    // its client pixels are the web view's, physical; Flutter's logical
    // pixels are those over the window's DPI scale.
    POINT pt = {};
    if (::GetCursorPos(&pt) && ::ScreenToClient(hwnd, &pt)) {
      const UINT dpi = ::GetDpiForWindow(hwnd);
      const double scale = dpi > 0 ? static_cast<double>(dpi) / 96.0 : 1.0;
      x = static_cast<double>(pt.x) / scale;
      y = static_cast<double>(pt.y) / scale;
      has_xy = true;
    }
  }
  TellUp(page->id, false, has_xy, x, y);
}

void CanvasChannel::CancelHold(Page* page) {
  if (page == nullptr) return;
  if (page->hold_hwnd != nullptr && ::IsWindow(page->hold_hwnd)) {
    ::KillTimer(page->hold_hwnd, kCanvasHoldTimerId);
  }
  page->hold_hwnd = nullptr;
  if (page->taps.cancel()) TellUp(page->id, true, false, 0, 0);
}

}  // namespace rapp
