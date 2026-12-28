#include "reader_channel.h"

#include <flutter/standard_method_codec.h>
#include <shlwapi.h>
#include <wrl.h>
#include <wrl/client.h>

#include <WebView2.h>

#include <algorithm>
#include <cstdint>
#include <iterator>
#include <utility>

#include "canvas_rules.h"
#include "reader_rules.h"
#include "webview2_env.h"

namespace rapp {

namespace {

using Microsoft::WRL::Callback;
using Microsoft::WRL::ComPtr;

constexpr char kReaderChannelName[] = "rapp/reader";
constexpr wchar_t kReaderHostClassName[] = L"RappReaderHost";

int64_t NowMs() { return static_cast<int64_t>(::GetTickCount64()); }

std::wstring Wide(std::string_view utf8) {
  if (utf8.empty()) return {};
  const int needed = ::MultiByteToWideChar(CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()), nullptr, 0);
  if (needed <= 0) return {};
  std::wstring out(static_cast<size_t>(needed), L'\0');
  ::MultiByteToWideChar(CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()), out.data(), needed);
  return out;
}

std::string Utf8(const wchar_t* wide) {
  if (wide == nullptr || wide[0] == L'\0') return {};
  const int needed = ::WideCharToMultiByte(CP_UTF8, 0, wide, -1, nullptr, 0, nullptr, nullptr);
  if (needed <= 1) return {};
  std::string out(static_cast<size_t>(needed - 1), '\0');
  ::WideCharToMultiByte(CP_UTF8, 0, wide, -1, out.data(), needed - 1, nullptr, nullptr);
  return out;
}

// A string WebView2 gives, then frees.
std::string Taken(LPWSTR s) {
  std::string out = Utf8(s);
  if (s != nullptr) ::CoTaskMemFree(s);
  return out;
}

std::filesystem::path ResolveReaderRoot() {
  wchar_t env_buf[MAX_PATH * 4] = {};
  const DWORD env_len =
      ::GetEnvironmentVariableW(L"RAPP_READER_ROOT", env_buf, static_cast<DWORD>(std::size(env_buf)));
  if (env_len > 0 && env_len < std::size(env_buf)) return std::filesystem::path(env_buf);
  wchar_t exe_buf[MAX_PATH * 4] = {};
  const DWORD exe_len = ::GetModuleFileNameW(nullptr, exe_buf, static_cast<DWORD>(std::size(exe_buf)));
  if (exe_len == 0 || exe_len >= std::size(exe_buf)) return {};
  return std::filesystem::path(exe_buf).parent_path() / L"data" / L"flutter_assets" / L"assets" / L"pages" / L"reader";
}

const std::string* ArgString(const flutter::EncodableMap* args, const char* key) {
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
  int v[6];
  for (int i = 0; i < 6; ++i) {
    v[i] = nibble(hex[static_cast<size_t>(i) + 1]);
    if (v[i] < 0) return false;
  }
  *r = static_cast<BYTE>((v[0] << 4) | v[1]);
  *g = static_cast<BYTE>((v[2] << 4) | v[3]);
  *b = static_cast<BYTE>((v[4] << 4) | v[5]);
  return true;
}

// The context menu items WebView2 has that the reader keeps: what copies.
bool KeptItem(const std::wstring& name) {
  return name == L"copy" || name == L"selectAll" || name == L"copyLinkLocation" || name == L"copyImage" ||
         name == L"copyImageLocation";
}

// Posted to a page's host window after a click in it: the keyboard goes to the page then, once the click (and the
// main window's WM_ACTIVATE, which gives Flutter's view the focus) is through.
constexpr UINT kReaderFocusMsg = WM_APP + 0x51;

// The keyboard is in [host] or a window of it (WebView2's are another process's, but their input is attached to ours,
// so GetFocus sees them).
bool HasKeyboard(HWND host) {
  const HWND focus = ::GetFocus();
  return host != nullptr && focus != nullptr && (focus == host || ::IsChild(host, focus));
}

}  // namespace

struct ReaderChannel::Page {
  ReaderChannel* owner = nullptr;
  std::string id;
  bool alive = true;
  // The page has loaded and has window.rapp; [given]: it has been given the document.
  bool ready = false;
  bool given = false;
  bool reloaded = false;

  std::filesystem::path dir;
  std::string doc;
  std::string theme;
  std::string compare;
  bool has_compare = false;
  std::string beside;
  bool has_beside = false;
  std::string panel_wanted;
  bool has_panel_wanted = false;
  std::string notes;
  std::string notes_words;
  bool has_notes = false;
  std::vector<std::pair<std::string, std::string>> menu;

  HWND host_hwnd = nullptr;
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
  COLORREF bg_color = RGB(18, 18, 18);
  bool has_bg = false;

  // A click or Return in the page just now: a link is followed only then.
  canvas::Taps taps;
};

ReaderChannel::ReaderChannel(flutter::BinaryMessenger* messenger, HWND main_hwnd, HWND view_hwnd)
    : main_hwnd_(main_hwnd),
      view_hwnd_(view_hwnd),
      root_(ResolveReaderRoot()),
      user_data_dir_(WebView2DataDir()),
      alive_(std::make_shared<bool>(true)),
      channel_(std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          messenger, kReaderChannelName, &flutter::StandardMethodCodec::GetInstance())) {
  EnsureWindowClassRegistered();
  channel_->SetMethodCallHandler([this](const auto& call, auto result) { HandleMethodCall(call, std::move(result)); });
}

ReaderChannel::~ReaderChannel() {
  *alive_ = false;
  if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) ::KillTimer(main_hwnd_, kReaderRestoreTimerId);
  if (channel_) channel_->SetMethodCallHandler(nullptr);
  for (auto& kv : pages_) DestroyPage(kv.second);
  pages_.clear();
}

void ReaderChannel::ParentMoved() {
  for (auto& kv : pages_) {
    if (kv.second && kv.second->controller) kv.second->controller->NotifyParentWindowPositionChanged();
  }
}

void ReaderChannel::SetMainHidden(bool hidden) {
  if (hidden) {
    main_hidden_ = true;
    if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) ::KillTimer(main_hwnd_, kReaderRestoreTimerId);
    for (auto& kv : pages_) ApplyFrame(kv.second);
    return;
  }
  if (!main_hidden_) return;
  main_hidden_ = false;
  // As the canvas: a moment for Flutter's first frame, and for the app lock to hide the reader if it locked meanwhile.
  if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) ::SetTimer(main_hwnd_, kReaderRestoreTimerId, 50, nullptr);
}

void ReaderChannel::OnRestoreTimer() {
  if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) ::KillTimer(main_hwnd_, kReaderRestoreTimerId);
  if (main_hidden_) return;
  for (auto& kv : pages_) ApplyFrame(kv.second);
}

void ReaderChannel::FocusFlutter() {
  // Flutter's view, not the main window: that does nothing with the focus but on WM_ACTIVATE.
  if (view_hwnd_ != nullptr && ::IsWindow(view_hwnd_)) {
    ::SetFocus(view_hwnd_);
  } else if (main_hwnd_ != nullptr && ::IsWindow(main_hwnd_)) {
    ::SetFocus(main_hwnd_);
  }
}

void ReaderChannel::OnActivate(UINT state) {
  if (state == WA_INACTIVE) {
    // Which page had the keyboard when the window went to the back (the focus is still there now).
    keyboard_page_.clear();
    for (const auto& kv : pages_) {
      if (kv.second->alive && HasKeyboard(kv.second->host_hwnd)) keyboard_page_ = kv.first;
    }
    return;
  }
  // Back by Alt+Tab or the taskbar: Win32Window gives Flutter's view the focus (WM_ACTIVATE), and the page is given
  // it again after that. By a click (WA_CLICKACTIVE) the click says where it goes.
  if (state != WA_ACTIVE || main_hidden_) return;
  const auto it = pages_.find(keyboard_page_);
  if (it != pages_.end() && it->second->alive && it->second->shown && it->second->host_hwnd != nullptr) {
    ::PostMessageW(it->second->host_hwnd, kReaderFocusMsg, 0, 0);
  }
}

void ReaderChannel::EnsureWindowClassRegistered() {
  static bool registered = false;
  if (registered) return;
  WNDCLASSEXW wc = {};
  wc.cbSize = sizeof(wc);
  wc.lpfnWndProc = &ReaderChannel::HostWndProc;
  wc.hInstance = ::GetModuleHandleW(nullptr);
  wc.hCursor = ::LoadCursorW(nullptr, IDC_ARROW);
  wc.lpszClassName = kReaderHostClassName;
  ::RegisterClassExW(&wc);
  registered = true;
}

LRESULT CALLBACK ReaderChannel::HostWndProc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) noexcept {
  auto* page = reinterpret_cast<Page*>(::GetWindowLongPtrW(hwnd, GWLP_USERDATA));
  switch (msg) {
    case WM_PARENTNOTIFY:
      if (page != nullptr) {
        const UINT child_msg = LOWORD(wparam);
        if (child_msg == WM_LBUTTONDOWN || child_msg == WM_POINTERDOWN) page->taps.down(NowMs());
        // A click of any button in the page, a drag to select too: the keys are the page's now (Ctrl+C, PageDown, Tab).
        if (child_msg == WM_LBUTTONDOWN || child_msg == WM_RBUTTONDOWN || child_msg == WM_MBUTTONDOWN ||
            child_msg == WM_POINTERDOWN) {
          ::PostMessageW(hwnd, kReaderFocusMsg, 0, 0);
        }
      }
      break;
    case WM_SETFOCUS:
    case kReaderFocusMsg:
      // Not when the page has the keyboard already (the click gave it): that would undo where the click put it.
      if (page != nullptr && page->alive && page->controller && !HasKeyboard(hwnd)) {
        page->controller->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
      }
      if (msg == kReaderFocusMsg) return 0;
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

void ReaderChannel::HandleMethodCall(const flutter::MethodCall<flutter::EncodableValue>& call,
                                     std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();
  const auto* args = std::get_if<flutter::EncodableMap>(call.arguments());
  const std::string* id_ptr = ArgString(args, "id");
  const std::string id = id_ptr ? *id_ptr : std::string();
  auto it = pages_.find(id);
  const std::shared_ptr<Page> page = it == pages_.end() ? nullptr : it->second;

  if (method == "readerAvailable") {
    result->Success(flutter::EncodableValue(WebView2Installed()));
    return;
  }
  if (method == "readerCreate") {
    HandleCreate(args, std::move(result));
    return;
  }
  if (method == "readerFrame") {
    HandleFrame(page, args);
    result->Success();
    return;
  }
  if (method == "readerFocus") {
    // Flutter's focus came to the page by Tab (back: Shift+Tab): its first link, or its last. Only by Tab: Dart does
    // not tell another focus (a menu closing, the app coming back), which would take the page to its first link.
    bool back = false;
    ArgBool(args, "back", &back);
    const bool moved = page && page->controller &&
                       SUCCEEDED(page->controller->MoveFocus(back ? COREWEBVIEW2_MOVE_FOCUS_REASON_PREVIOUS
                                                                  : COREWEBVIEW2_MOVE_FOCUS_REASON_NEXT));
    result->Success(flutter::EncodableValue(moved));
    return;
  }
  if (method == "readerClose") {
    if (page) {
      pages_.erase(it);
      DestroyPage(page);
    }
    result->Success();
    return;
  }
  if (method == "readerBeside") {
    if (const std::string* state = ArgString(args, "state"); page && state) {
      page->beside = *state;
      page->has_beside = true;
      if (page->given) Run(page, reader::beside(*state));
    }
    result->Success(flutter::EncodableValue(true));
    return;
  }
  if (method == "readerPanel") {
    if (page) {
      const std::string* name = ArgString(args, "panel");
      if (page->given) {
        Run(page, reader::panel(name ? *name : std::string()));
      } else {
        page->panel_wanted = name ? *name : std::string();
        page->has_panel_wanted = true;
      }
    }
    result->Success(flutter::EncodableValue(true));
    return;
  }
  if (method == "readerUpdate") {
    const std::string* doc = ArgString(args, "doc");
    const std::string* words = ArgString(args, "words");
    if (page && doc && words) {
      page->doc = *doc;
      if (page->given && page->webview) {
        std::weak_ptr<Page> weak = page;
        std::shared_ptr<bool> alive = alive_;
        page->webview->ExecuteScript(
            Wide(reader::update(*doc, *words)).c_str(),
            Callback<ICoreWebView2ExecuteScriptCompletedHandler>([this, weak, alive](HRESULT hr, LPCWSTR json) -> HRESULT {
              if (!*alive) return S_OK;
              auto p = weak.lock();
              if (!p || !p->alive) return S_OK;
              // 0: the page could not take it; Dart shows the document its own way.
              if (SUCCEEDED(hr) && json != nullptr && std::wstring(json) == L"0") Tell("readerFailed", p->id);
              return S_OK;
            }).Get());
      }
    }
    result->Success(flutter::EncodableValue(true));
    return;
  }
  if (method == "readerMenu") {
    if (page) {
      page->menu.clear();
      if (args) {
        auto items = args->find(flutter::EncodableValue("items"));
        if (items != args->end()) {
          if (const auto* list = std::get_if<flutter::EncodableList>(&items->second)) {
            for (const auto& v : *list) {
              const auto* item = std::get_if<flutter::EncodableMap>(&v);
              const std::string* act = ArgString(item, "act");
              const std::string* label = ArgString(item, "label");
              if (act && label) page->menu.emplace_back(*act, *label);
            }
          }
        }
      }
    }
    result->Success(flutter::EncodableValue(true));
    return;
  }
  if (method == "readerNotes") {
    const std::string* notes = ArgString(args, "notes");
    const std::string* words = ArgString(args, "words");
    if (page && notes && words) {
      page->notes = *notes;
      page->notes_words = *words;
      page->has_notes = true;
      if (page->given) Run(page, reader::notes(*notes, *words));
    }
    result->Success(flutter::EncodableValue(true));
    return;
  }
  if (method == "readerGoTo") {
    const std::string* key = ArgString(args, "key");
    if (!page || !key || !page->given || !page->webview) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    std::shared_ptr<flutter::MethodResult<flutter::EncodableValue>> shared(std::move(result));
    std::shared_ptr<bool> alive = alive_;
    const HRESULT run_hr = page->webview->ExecuteScript(
        Wide(reader::go_to(*key)).c_str(),
        Callback<ICoreWebView2ExecuteScriptCompletedHandler>([shared, alive](HRESULT hr, LPCWSTR json) -> HRESULT {
          if (*alive) shared->Success(flutter::EncodableValue(SUCCEEDED(hr) && json != nullptr && std::wstring(json) == L"true"));
          return S_OK;
        }).Get());
    // The answer never comes: Dart is answered now.
    if (FAILED(run_hr)) shared->Success(flutter::EncodableValue(false));
    return;
  }
  if (method == "readerSection") {
    bool whole = false;
    ArgBool(args, "whole", &whole);
    if (!page || !page->given || !page->webview) {
      result->Success();
      return;
    }
    std::shared_ptr<flutter::MethodResult<flutter::EncodableValue>> shared(std::move(result));
    std::shared_ptr<bool> alive = alive_;
    const HRESULT run_hr = page->webview->ExecuteScript(
        Wide(reader::section(whole)).c_str(),
        Callback<ICoreWebView2ExecuteScriptCompletedHandler>([shared, alive](HRESULT hr, LPCWSTR json) -> HRESULT {
          if (!*alive) return S_OK;
          const auto text = SUCCEEDED(hr) && json != nullptr ? reader::json_string(Utf8(json)) : std::nullopt;
          if (text && !text->empty() && text->front() == '{') {
            shared->Success(flutter::EncodableValue(*text));
          } else {
            shared->Success();
          }
          return S_OK;
        }).Get());
    if (FAILED(run_hr)) shared->Success();
    return;
  }
  result->NotImplemented();
}

void ReaderChannel::HandleCreate(const flutter::EncodableMap* args,
                                 std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string* id = ArgString(args, "id");
  const std::string* path = ArgString(args, "path");
  const std::string* doc = ArgString(args, "doc");
  const std::string* compare = ArgString(args, "compare");
  const std::string* theme = ArgString(args, "theme");
  if (!id || id->empty()) {
    result->Error("args", "readerCreate takes id, path, theme and doc or compare");
    return;
  }
  if (!path || !theme || (!doc && !compare)) {
    // As on the Mac: the reader cannot be, and Dart shows the document its own way.
    result->Success();
    Tell("readerFailed", *id);
    return;
  }
  if (auto old = pages_.find(*id); old != pages_.end()) {
    auto gone = old->second;
    pages_.erase(old);
    DestroyPage(gone);
  }
  if (!WebView2Installed()) {
    result->Success();
    Tell("readerFailed", *id);
    return;
  }
  auto page = std::make_shared<Page>();
  page->owner = this;
  page->id = *id;
  page->dir = std::filesystem::u8path(*path).parent_path();
  page->doc = doc ? *doc : std::string("{}");
  page->theme = *theme;
  page->has_compare = compare != nullptr;
  if (compare) page->compare = *compare;
  page->host_hwnd = ::CreateWindowExW(0, kReaderHostClassName, L"", WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 0, 0,
                                      0, main_hwnd_, nullptr, ::GetModuleHandleW(nullptr), nullptr);
  if (page->host_hwnd == nullptr) {
    result->Success();
    Tell("readerFailed", *id);
    return;
  }
  ::SetWindowLongPtrW(page->host_hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(page.get()));
  ::SetWindowPos(page->host_hwnd, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
  pages_[*id] = page;
  result->Success();
  StartWebView(page);
}

void ReaderChannel::StartWebView(const std::shared_ptr<Page>& page) {
  const ComPtr<ICoreWebView2EnvironmentOptions> options = MakeWebView2Options();
  if (!options) {
    Tell("readerFailed", page->id);
    return;
  }
  std::weak_ptr<Page> weak_page = page;
  std::shared_ptr<bool> alive = alive_;
  const wchar_t* data_dir = user_data_dir_.empty() ? nullptr : user_data_dir_.c_str();
  const HRESULT hr = ::CreateCoreWebView2EnvironmentWithOptions(
      nullptr, data_dir, options.Get(),
      Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>([this, weak_page, alive](
                                                                              HRESULT env_hr,
                                                                              ICoreWebView2Environment* env) -> HRESULT {
        if (!*alive) return S_OK;
        auto p = weak_page.lock();
        if (!p || !p->alive) return S_OK;
        if (FAILED(env_hr) || env == nullptr) {
          Tell("readerFailed", p->id);
          return S_OK;
        }
        p->env = env;
        auto on_controller = Callback<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
                [this, weak_page, alive](HRESULT hr2, ICoreWebView2Controller* controller) -> HRESULT {
                  if (!*alive) {
                    if (controller) controller->Close();
                    return S_OK;
                  }
                  auto p2 = weak_page.lock();
                  if (!p2 || !p2->alive) {
                    if (controller) controller->Close();
                    return S_OK;
                  }
                  ComPtr<ICoreWebView2> webview;
                  if (FAILED(hr2) || controller == nullptr || FAILED(controller->get_CoreWebView2(&webview)) || !webview) {
                    if (controller) controller->Close();
                    Tell("readerFailed", p2->id);
                    return S_OK;
                  }
                  p2->controller = controller;
                  p2->webview = webview;

                  ComPtr<ICoreWebView2Settings> settings;
                  if (SUCCEEDED(webview->get_Settings(&settings)) && settings) {
                    settings->put_IsWebMessageEnabled(FALSE);
                    settings->put_AreHostObjectsAllowed(FALSE);
                    settings->put_AreDevToolsEnabled(FALSE);
                    // The menu of a right click is there for Copy (and the app's items); the rest is taken out below.
                    settings->put_AreDefaultContextMenusEnabled(TRUE);
                    settings->put_IsStatusBarEnabled(FALSE);
                    // Ctrl and the wheel make the words bigger, as in a browser.
                    settings->put_IsZoomControlEnabled(TRUE);
                    ComPtr<ICoreWebView2Settings3> s3;
                    if (SUCCEEDED(settings.As(&s3)) && s3) s3->put_AreBrowserAcceleratorKeysEnabled(FALSE);
                    ComPtr<ICoreWebView2Settings4> s4;
                    if (SUCCEEDED(settings.As(&s4)) && s4) {
                      s4->put_IsPasswordAutosaveEnabled(FALSE);
                      s4->put_IsGeneralAutofillEnabled(FALSE);
                    }
                    ComPtr<ICoreWebView2Settings6> s6;
                    if (SUCCEEDED(settings.As(&s6)) && s6) s6->put_IsSwipeNavigationEnabled(FALSE);
                  }

                  // The reader's own files under rapp-app://reader/, the pictures of the document's directory under
                  // rapp-copy://page/; everything else 404.
                  webview->AddWebResourceRequestedFilter(L"*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
                  EventRegistrationToken res_tok = {};
                  webview->add_WebResourceRequested(
                      Callback<ICoreWebView2WebResourceRequestedEventHandler>(
                          [this, weak_page, alive](ICoreWebView2*, ICoreWebView2WebResourceRequestedEventArgs* args) -> HRESULT {
                            if (!*alive || !args) return S_OK;
                            auto p3 = weak_page.lock();
                            if (!p3 || !p3->alive || !p3->env) return S_OK;
                            ComPtr<ICoreWebView2WebResourceRequest> req;
                            if (FAILED(args->get_Request(&req)) || !req) return S_OK;
                            LPWSTR uri_w = nullptr;
                            if (FAILED(req->get_Uri(&uri_w)) || !uri_w) return S_OK;
                            const std::string uri = Taken(uri_w);
                            auto f = reader::page_file(uri, root_);
                            if (!f) f = reader::picture(uri, p3->dir);
                            ComPtr<ICoreWebView2WebResourceResponse> resp;
                            if (f) {
                              ComPtr<IStream> stream;
                              if (SUCCEEDED(::SHCreateStreamOnFileEx(f->c_str(), STGM_READ | STGM_SHARE_DENY_WRITE,
                                                                     FILE_ATTRIBUTE_NORMAL, FALSE, nullptr, &stream)) &&
                                  stream) {
                                const std::wstring headers = L"Content-Type: " + Wide(reader::mime(*f));
                                if (SUCCEEDED(p3->env->CreateWebResourceResponse(stream.Get(), 200, L"OK", headers.c_str(),
                                                                                 &resp)) &&
                                    resp) {
                                  args->put_Response(resp.Get());
                                  return S_OK;
                                }
                              }
                            }
                            if (SUCCEEDED(p3->env->CreateWebResourceResponse(nullptr, 404, L"Not Found", L"", &resp)) && resp) {
                              args->put_Response(resp.Get());
                            }
                            return S_OK;
                          })
                          .Get(),
                      &res_tok);

                  // Return or Space in the page counts as a click, for a link followed by the keyboard.
                  EventRegistrationToken accel_tok = {};
                  controller->add_AcceleratorKeyPressed(
                      Callback<ICoreWebView2AcceleratorKeyPressedEventHandler>(
                          [weak_page, alive](ICoreWebView2Controller*, ICoreWebView2AcceleratorKeyPressedEventArgs* args) -> HRESULT {
                            if (!*alive || !args) return S_OK;
                            auto p3 = weak_page.lock();
                            if (!p3 || !p3->alive) return S_OK;
                            COREWEBVIEW2_KEY_EVENT_KIND kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                            UINT vk = 0;
                            if (SUCCEEDED(args->get_KeyEventKind(&kind)) && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN &&
                                SUCCEEDED(args->get_VirtualKey(&vk)) && (vk == VK_RETURN || vk == VK_SPACE)) {
                              p3->taps.key(NowMs());
                            }
                            return S_OK;
                          })
                          .Get(),
                      &accel_tok);

                  // Tab past the page's last link (or Shift+Tab before its first): the keyboard goes back to Flutter's view,
                  // and Dart moves its focus on from the reader (gui/lib/view/desk_reader.dart).
                  EventRegistrationToken move_tok = {};
                  controller->add_MoveFocusRequested(
                      Callback<ICoreWebView2MoveFocusRequestedEventHandler>(
                          [this, weak_page, alive](ICoreWebView2Controller*, ICoreWebView2MoveFocusRequestedEventArgs* args) -> HRESULT {
                            if (!*alive || !args) return S_OK;
                            auto p3 = weak_page.lock();
                            if (!p3 || !p3->alive) return S_OK;
                            COREWEBVIEW2_MOVE_FOCUS_REASON reason = COREWEBVIEW2_MOVE_FOCUS_REASON_NEXT;
                            if (FAILED(args->get_Reason(&reason)) || reason == COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) {
                              return S_OK;
                            }
                            args->put_Handled(TRUE);
                            FocusFlutter();
                            Tell("readerFocusOut", p3->id,
                                 {{flutter::EncodableValue("forward"),
                                   flutter::EncodableValue(reason == COREWEBVIEW2_MOVE_FOCUS_REASON_NEXT)}});
                            return S_OK;
                          })
                          .Get(),
                      &move_tok);

                  // The page has the keyboard (a click in it, or Tab): Dart's focus is the reader's then, so that Tab
                  // from the page goes on from it.
                  EventRegistrationToken got_tok = {};
                  controller->add_GotFocus(Callback<ICoreWebView2FocusChangedEventHandler>(
                                               [this, weak_page, alive](ICoreWebView2Controller*, IUnknown*) -> HRESULT {
                                                 if (!*alive) return S_OK;
                                                 auto p3 = weak_page.lock();
                                                 if (p3 && p3->alive) Tell("readerFocused", p3->id);
                                                 return S_OK;
                                               })
                                               .Get(),
                                           &got_tok);

                  // The page loads; an address goes to the system's browser and another file of the directory to the
                  // app, only right after a click (WebView2 calls a script's navigation user-initiated too, so the
                  // click is the host window's: WM_PARENTNOTIFY); anything else is cancelled (reader_rules.h).
                  EventRegistrationToken nav_tok = {};
                  webview->add_NavigationStarting(
                      Callback<ICoreWebView2NavigationStartingEventHandler>(
                          [this, weak_page, alive](ICoreWebView2*, ICoreWebView2NavigationStartingEventArgs* args) -> HRESULT {
                            if (!*alive || !args) return S_OK;
                            auto p3 = weak_page.lock();
                            LPWSTR uri_w = nullptr;
                            if (!p3 || !p3->alive || FAILED(args->get_Uri(&uri_w)) || !uri_w) {
                              args->put_Cancel(TRUE);
                              return S_OK;
                            }
                            const std::string uri = Taken(uri_w);
                            const int64_t now = NowMs();
                            p3->taps.lift_if_released((::GetAsyncKeyState(VK_LBUTTON) & 0x8000) != 0, now);
                            // Return held down now is a link followed by the keyboard, whether or not
                            // AcceleratorKeyPressed told of it (it need not, for a key that types).
                            if ((::GetAsyncKeyState(VK_RETURN) & 0x8000) != 0) {
                              p3->taps.key(now);
                            }
                            std::string rel;
                            switch (reader::decide(uri, true, p3->taps.just_now(now), &rel)) {
                              case reader::Nav::allow:
                                break;
                              case reader::Nav::web:
                                args->put_Cancel(TRUE);
                                Tell("pageUrl", p3->id, {{flutter::EncodableValue("url"), flutter::EncodableValue(uri)}});
                                break;
                              case reader::Nav::open:
                                args->put_Cancel(TRUE);
                                Tell("readerOpen", p3->id, {{flutter::EncodableValue("rel"), flutter::EncodableValue(rel)}});
                                break;
                              case reader::Nav::cancel:
                                args->put_Cancel(TRUE);
                                break;
                            }
                            return S_OK;
                          })
                          .Get(),
                      &nav_tok);

                  // Frames go nowhere (the page has none of its own).
                  EventRegistrationToken frame_tok = {};
                  webview->add_FrameNavigationStarting(
                      Callback<ICoreWebView2NavigationStartingEventHandler>(
                          [](ICoreWebView2*, ICoreWebView2NavigationStartingEventArgs* args) -> HRESULT {
                            if (args) args->put_Cancel(TRUE);
                            return S_OK;
                          })
                          .Get(),
                      &frame_tok);

                  // A new window is never made; a link that asks for one is a link.
                  EventRegistrationToken win_tok = {};
                  webview->add_NewWindowRequested(
                      Callback<ICoreWebView2NewWindowRequestedEventHandler>(
                          [this, weak_page, alive](ICoreWebView2*, ICoreWebView2NewWindowRequestedEventArgs* args) -> HRESULT {
                            if (!args) return S_OK;
                            args->put_Handled(TRUE);
                            if (!*alive) return S_OK;
                            auto p3 = weak_page.lock();
                            LPWSTR uri_w = nullptr;
                            if (!p3 || !p3->alive || FAILED(args->get_Uri(&uri_w)) || !uri_w) return S_OK;
                            const std::string uri = Taken(uri_w);
                            const int64_t now = NowMs();
                            p3->taps.lift_if_released((::GetAsyncKeyState(VK_LBUTTON) & 0x8000) != 0, now);
                            // Return held down now is a link followed by the keyboard, whether or not
                            // AcceleratorKeyPressed told of it (it need not, for a key that types).
                            if ((::GetAsyncKeyState(VK_RETURN) & 0x8000) != 0) {
                              p3->taps.key(now);
                            }
                            if (reader::decide(uri, true, p3->taps.just_now(now)) == reader::Nav::web) {
                              Tell("pageUrl", p3->id, {{flutter::EncodableValue("url"), flutter::EncodableValue(uri)}});
                            }
                            return S_OK;
                          })
                          .Get(),
                      &win_tok);

                  // The page is in, with window.rapp (its script is deferred): it gets the document.
                  EventRegistrationToken done_tok = {};
                  webview->add_NavigationCompleted(
                      Callback<ICoreWebView2NavigationCompletedEventHandler>(
                          [this, weak_page, alive](ICoreWebView2* sender, ICoreWebView2NavigationCompletedEventArgs* args) -> HRESULT {
                            if (!*alive || !args || !sender) return S_OK;
                            auto p3 = weak_page.lock();
                            if (!p3 || !p3->alive) return S_OK;
                            BOOL ok = FALSE;
                            args->get_IsSuccess(&ok);
                            LPWSTR src_w = nullptr;
                            if (FAILED(sender->get_Source(&src_w)) || !src_w) return S_OK;
                            const std::string src = Taken(src_w);
                            if (ok == TRUE && reader::is_page(src)) {
                              p3->ready = true;
                              Give(p3);
                            }
                            return S_OK;
                          })
                          .Get(),
                      &done_tok);

                  // Its process ended: loaded again once; when it ends again Dart shows the document its own way.
                  EventRegistrationToken fail_tok = {};
                  webview->add_ProcessFailed(
                      Callback<ICoreWebView2ProcessFailedEventHandler>(
                          [this, weak_page, alive](ICoreWebView2*, ICoreWebView2ProcessFailedEventArgs* args) -> HRESULT {
                            if (!*alive || !args) return S_OK;
                            auto p3 = weak_page.lock();
                            if (!p3 || !p3->alive) return S_OK;
                            COREWEBVIEW2_PROCESS_FAILED_KIND kind = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
                            args->get_ProcessFailedKind(&kind);
                            if (kind != COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED &&
                                kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED &&
                                kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE) {
                              return S_OK;
                            }
                            p3->ready = false;
                            p3->given = false;
                            if (!p3->reloaded && kind != COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED && p3->webview) {
                              p3->reloaded = true;
                              p3->webview->Reload();
                            } else {
                              Tell("readerFailed", p3->id);
                            }
                            return S_OK;
                          })
                          .Get(),
                      &fail_tok);

                  // The menu of a right click: what copies, and the app's items (note, highlight, rewrite this paragraph; their words are Dart's) over a selection.
                  ComPtr<ICoreWebView2_11> webview11;
                  if (SUCCEEDED(webview.As(&webview11)) && webview11) {
                    EventRegistrationToken menu_tok = {};
                    webview11->add_ContextMenuRequested(
                        Callback<ICoreWebView2ContextMenuRequestedEventHandler>(
                            [this, weak_page, alive](ICoreWebView2*, ICoreWebView2ContextMenuRequestedEventArgs* args) -> HRESULT {
                              if (!*alive || !args) return S_OK;
                              auto p3 = weak_page.lock();
                              if (!p3 || !p3->alive) return S_OK;
                              ComPtr<ICoreWebView2ContextMenuItemCollection> items;
                              if (FAILED(args->get_MenuItems(&items)) || !items) return S_OK;
                              UINT32 count = 0;
                              items->get_Count(&count);
                              for (UINT32 i = count; i > 0; --i) {
                                ComPtr<ICoreWebView2ContextMenuItem> item;
                                if (FAILED(items->GetValueAtIndex(i - 1, &item)) || !item) continue;
                                LPWSTR name_w = nullptr;
                                std::wstring name;
                                if (SUCCEEDED(item->get_Name(&name_w)) && name_w) {
                                  name = name_w;
                                  ::CoTaskMemFree(name_w);
                                }
                                if (!KeptItem(name)) items->RemoveValueAtIndex(i - 1);
                              }
                              ComPtr<ICoreWebView2Environment9> env9;
                              if (p3->menu.empty() || !p3->env || FAILED(p3->env.As(&env9)) || !env9) return S_OK;
                              items->get_Count(&count);
                              if (count > 0) {
                                ComPtr<ICoreWebView2ContextMenuItem> line;
                                if (SUCCEEDED(env9->CreateContextMenuItem(L"", nullptr, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
                                                                          &line)) &&
                                    line) {
                                  items->InsertValueAtIndex(count++, line.Get());
                                }
                              }
                              for (const auto& [act, label] : p3->menu) {
                                ComPtr<ICoreWebView2ContextMenuItem> mine;
                                if (FAILED(env9->CreateContextMenuItem(Wide(label).c_str(), nullptr,
                                                                       COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, &mine)) ||
                                    !mine) {
                                  continue;
                                }
                                const std::string chosen = act;
                                EventRegistrationToken pick_tok = {};
                                mine->add_CustomItemSelected(
                                    Callback<ICoreWebView2CustomItemSelectedEventHandler>(
                                        [this, weak_page, alive, chosen](ICoreWebView2ContextMenuItem*, IUnknown*) -> HRESULT {
                                          if (!*alive) return S_OK;
                                          auto p4 = weak_page.lock();
                                          if (p4 && p4->alive) Pick(p4, chosen);
                                          return S_OK;
                                        })
                                        .Get(),
                                    &pick_tok);
                                items->InsertValueAtIndex(count++, mine.Get());
                              }
                              return S_OK;
                            })
                            .Get(),
                        &menu_tok);
                  }

                  // The microphone, the camera and the rest are the app's, not the page's.
                  EventRegistrationToken perm_tok = {};
                  webview->add_PermissionRequested(
                      Callback<ICoreWebView2PermissionRequestedEventHandler>(
                          [](ICoreWebView2*, ICoreWebView2PermissionRequestedEventArgs* args) -> HRESULT {
                            if (args) args->put_State(COREWEBVIEW2_PERMISSION_STATE_DENY);
                            return S_OK;
                          })
                          .Get(),
                      &perm_tok);

                  ApplyBackground(p2);
                  ApplyFrame(p2);
                  p2->webview->Navigate(Wide(reader::kPage).c_str());
                  return S_OK;
                });
        // In private: nothing of the page stays (cookies, storage), as on the Mac. Only the controller's options are
        // private; the environment's stay the canvas's (webview2_env.h).
        HRESULT ctrl_hr = E_FAIL;
        ComPtr<ICoreWebView2Environment10> env10;
        ComPtr<ICoreWebView2ControllerOptions> ctrl_options;
        if (SUCCEEDED(p->env.As(&env10)) && env10 && SUCCEEDED(env10->CreateCoreWebView2ControllerOptions(&ctrl_options)) &&
            ctrl_options) {
          ctrl_options->put_IsInPrivateModeEnabled(TRUE);
          ctrl_hr = env10->CreateCoreWebView2ControllerWithOptions(p->host_hwnd, ctrl_options.Get(), on_controller.Get());
        } else {
          ctrl_hr = env->CreateCoreWebView2Controller(p->host_hwnd, on_controller.Get());
        }
        if (FAILED(ctrl_hr)) Tell("readerFailed", p->id);
        return S_OK;
      }).Get());
  if (FAILED(hr)) Tell("readerFailed", page->id);
}

void ReaderChannel::Give(const std::shared_ptr<Page>& page) {
  if (!page || page->given || !page->ready) return;
  page->given = true;
  Run(page, page->has_compare ? reader::compare(page->compare, page->theme) : reader::show(page->doc, page->theme));
  if (page->has_beside) Run(page, reader::beside(page->beside));
  if (page->has_notes) Run(page, reader::notes(page->notes, page->notes_words));
  if (page->has_panel_wanted) Run(page, reader::panel(page->panel_wanted));
  page->has_panel_wanted = false;
}

void ReaderChannel::Run(const std::shared_ptr<Page>& page, const std::string& script) {
  if (!page || !page->webview || script.empty()) return;
  page->webview->ExecuteScript(Wide(script).c_str(), nullptr);
}

void ReaderChannel::Pick(const std::shared_ptr<Page>& page, const std::string& act) {
  if (!page || !page->given || !page->webview) return;
  std::weak_ptr<Page> weak = page;
  std::shared_ptr<bool> alive = alive_;
  page->webview->ExecuteScript(
      Wide(reader::kPicked).c_str(),
      Callback<ICoreWebView2ExecuteScriptCompletedHandler>([this, weak, alive, act](HRESULT hr, LPCWSTR json) -> HRESULT {
        if (!*alive) return S_OK;
        auto p = weak.lock();
        if (!p || !p->alive) return S_OK;
        const std::string picked = SUCCEEDED(hr) && json != nullptr ? reader::picked(Utf8(json)) : std::string("null");
        Tell("readerPicked", p->id,
             {{flutter::EncodableValue("act"), flutter::EncodableValue(act)},
              {flutter::EncodableValue("picked"), flutter::EncodableValue(picked)}});
        return S_OK;
      }).Get());
}

void ReaderChannel::ApplyBackground(const std::shared_ptr<Page>& page) {
  if (!page || !page->has_bg || !page->controller) return;
  ComPtr<ICoreWebView2Controller2> ctrl2;
  if (SUCCEEDED(page->controller.As(&ctrl2)) && ctrl2) {
    COREWEBVIEW2_COLOR color = {255, GetRValue(page->bg_color), GetGValue(page->bg_color), GetBValue(page->bg_color)};
    ctrl2->put_DefaultBackgroundColor(color);
  }
}

void ReaderChannel::ApplyFrame(const std::shared_ptr<Page>& page) {
  if (!page || page->host_hwnd == nullptr) return;
  const bool visible = !main_hidden_ && page->has_frame && page->shown && page->width >= 1 && page->height >= 1;
  if (visible) {
    ::SetWindowPos(page->host_hwnd, HWND_TOP, page->x, page->y, page->width, page->height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if (page->controller) {
      page->controller->put_Bounds(RECT{0, 0, page->width, page->height});
      page->controller->put_IsVisible(TRUE);
    }
  } else {
    page->taps.cancel();
    ::ShowWindow(page->host_hwnd, SW_HIDE);
    if (page->controller) page->controller->put_IsVisible(FALSE);
  }
}

void ReaderChannel::HandleFrame(const std::shared_ptr<Page>& page, const flutter::EncodableMap* args) {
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
  if (const std::string* bg = ArgString(args, "bg"); bg && *bg != page->bg) {
    BYTE r = 0, g = 0, b = 0;
    if (ParseHexColor(*bg, &r, &g, &b)) {
      page->bg = *bg;
      page->bg_color = RGB(r, g, b);
      page->has_bg = true;
      ApplyBackground(page);
      if (page->host_hwnd != nullptr) ::InvalidateRect(page->host_hwnd, nullptr, TRUE);
    }
  }
  ApplyFrame(page);
}

void ReaderChannel::DestroyPage(const std::shared_ptr<Page>& page) {
  if (!page) return;
  page->alive = false;
  page->ready = false;
  page->given = false;
  if (page->controller) {
    page->controller->Close();
    page->controller.Reset();
  }
  page->webview.Reset();
  page->env.Reset();
  if (page->host_hwnd != nullptr) {
    HWND host = page->host_hwnd;
    page->host_hwnd = nullptr;
    if (::IsWindow(host)) {
      ::SetWindowLongPtrW(host, GWLP_USERDATA, 0);
      ::DestroyWindow(host);
    }
  }
}

void ReaderChannel::Tell(const std::string& method, const std::string& id, flutter::EncodableMap more) {
  if (!*alive_ || !channel_) return;
  more[flutter::EncodableValue("id")] = flutter::EncodableValue(id);
  channel_->InvokeMethod(method, std::make_unique<flutter::EncodableValue>(std::move(more)));
}

}  // namespace rapp
