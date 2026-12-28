#ifndef RUNNER_WEBVIEW2_ENV_H_
#define RUNNER_WEBVIEW2_ENV_H_

// What every WebView2 of the app is made with (canvas plan D; SF-261228-01): the canvas and the reader share one user
// data folder, so one browser process, and WebView2 refuses a second environment on that folder whose options differ.
// So both take their options from here: the schemes rapp-app (the app's own pages, the canvas's and the reader's),
// rapp-do (the canvas's actions) and rapp-copy (the reader's pictures, from the document's directory).

#include <windows.h>
#include <shlobj.h>
#include <wrl.h>
#include <wrl/client.h>

#include <WebView2.h>
#include <WebView2EnvironmentOptions.h>

#include <filesystem>
#include <iterator>
#include <string>

namespace rapp {

// The options, or null when they cannot be made.
inline Microsoft::WRL::ComPtr<ICoreWebView2EnvironmentOptions> MakeWebView2Options() {
  using Microsoft::WRL::ComPtr;
  using Microsoft::WRL::Make;
  auto options = Make<CoreWebView2EnvironmentOptions>();
  if (!options) return nullptr;
  ComPtr<ICoreWebView2EnvironmentOptions4> options4;
  if (FAILED(options.As(&options4)) || !options4) return nullptr;

  auto app_scheme = Make<CoreWebView2CustomSchemeRegistration>(L"rapp-app");
  auto do_scheme = Make<CoreWebView2CustomSchemeRegistration>(L"rapp-do");
  auto copy_scheme = Make<CoreWebView2CustomSchemeRegistration>(L"rapp-copy");
  if (!app_scheme || !do_scheme || !copy_scheme) return nullptr;
  app_scheme->put_TreatAsSecure(TRUE);
  app_scheme->put_HasAuthorityComponent(TRUE);
  const wchar_t* app_origins[] = {L"rapp-app://canvas", L"rapp-app://reader"};
  app_scheme->SetAllowedOrigins(2, app_origins);

  do_scheme->put_TreatAsSecure(FALSE);
  do_scheme->put_HasAuthorityComponent(FALSE);

  copy_scheme->put_TreatAsSecure(TRUE);
  copy_scheme->put_HasAuthorityComponent(TRUE);
  const wchar_t* copy_origins[] = {L"rapp-app://reader"};
  copy_scheme->SetAllowedOrigins(1, copy_origins);

  ICoreWebView2CustomSchemeRegistration* regs[] = {app_scheme.Get(), do_scheme.Get(), copy_scheme.Get()};
  if (FAILED(options4->SetCustomSchemeRegistrations(3, regs))) return nullptr;
  ComPtr<ICoreWebView2EnvironmentOptions> out;
  if (FAILED(options.As(&out))) return nullptr;
  return out;
}

// The user data folder every WebView2 of the app shares: %LOCALAPPDATA%\\rapp\\WebView2; empty when there is no such folder.
inline std::wstring WebView2DataDir() {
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

// Whether WebView2's runtime is on this computer.
inline bool WebView2Installed() {
  LPWSTR version = nullptr;
  const HRESULT hr = ::GetAvailableCoreWebView2BrowserVersionString(nullptr, &version);
  const bool there = SUCCEEDED(hr) && version != nullptr && version[0] != L'\0';
  if (version != nullptr) ::CoTaskMemFree(version);
  return there;
}

}  // namespace rapp

#endif  // RUNNER_WEBVIEW2_ENV_H_
