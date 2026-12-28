#ifndef RUNNER_CANVAS_CHANNEL_H_
#define RUNNER_CANVAS_CHANNEL_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>

#include <filesystem>
#include <map>
#include <memory>
#include <string>

namespace rapp {

constexpr UINT_PTR kCanvasRestoreTimerId = 0x534F;
// On a page's host or detached window while a press a hold was taken from is
// going on: polls the left button, whose release WebView2 does not report.
constexpr UINT_PTR kCanvasHoldTimerId = 0x5350;

// Implements the `rapp/canvas` MethodChannel on Windows using WebView2
// (canvas plan D, Tasks 5-6; spec section 10, U18, D34).
//
// Each canvas id owns a child host HWND placed above Flutter inside the main
// window, which can detach into a top-level window and re-attach without
// reloading the page. Navigation is restricted by `gui/desktop/canvas_rules.h`.
class CanvasChannel {
 public:
  CanvasChannel(flutter::BinaryMessenger* messenger, HWND main_hwnd);
  ~CanvasChannel();

  CanvasChannel(const CanvasChannel&) = delete;
  CanvasChannel& operator=(const CanvasChannel&) = delete;

  // Called from FlutterWindow on WM_MOVE so embedded WebView2 controllers
  // update their screen-space geometry.
  void ParentMoved();

  // Called from FlutterWindow when the main window hides/minimizes or restores
  // so embedded WebView2 views cannot flash over the app lock screen.
  void SetMainHidden(bool hidden);

  // Called from FlutterWindow on WM_TIMER with kCanvasRestoreTimerId.
  void OnRestoreTimer();

 private:
  struct Page;

  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  void HandleCreate(const std::string& id);
  void HandleFrame(const std::shared_ptr<Page>& page,
                   const flutter::EncodableMap* args);
  void HandleScript(const std::shared_ptr<Page>& page,
                    const std::string& method,
                    const flutter::EncodableMap* args);
  void HandleDetach(const std::shared_ptr<Page>& page,
                    const std::string& title);
  void HandleAttach(const std::shared_ptr<Page>& page);
  void HandleRaise(const std::shared_ptr<Page>& page);
  void HandleShowMain();
  void HandleClose(const std::string& id);

  void StartWebView(const std::shared_ptr<Page>& page);
  void ApplyFrame(const std::shared_ptr<Page>& page);
  void ApplyBackground(const std::shared_ptr<Page>& page);
  void DestroyPage(const std::shared_ptr<Page>& page);
  void Tell(const std::string& id, const std::string& what,
            const std::string* url = nullptr,
            const std::string* why = nullptr);
  // The end of a press a hold was taken from (round-table spec section 13):
  // `{"what":"up","x","y"}` in logical pixels from the web view's top left
  // (no x, y when not known), or `{"what":"up","cancel":true}`.
  void TellUp(const std::string& id, bool cancelled, bool has_xy, double x,
              double y);
  // Starts polling the left button for the end of the hold just taken.
  void WatchHold(Page* page);
  // kCanvasHoldTimerId fired on [hwnd]: the button let go ends the hold.
  void PollHold(Page* page, HWND hwnd);
  // The press ended (let go): its hold is told with where the cursor is now.
  void EndHold(Page* page);
  // The press will not be seen to its end (the view moves or hides, its
  // process failed): a hold taken from it is told cancelled.
  void CancelHold(Page* page);

  static void EnsureWindowClassesRegistered();
  static LRESULT CALLBACK HostWndProc(HWND hwnd, UINT msg, WPARAM wparam,
                                      LPARAM lparam) noexcept;
  static LRESULT CALLBACK DetachedWndProc(HWND hwnd, UINT msg, WPARAM wparam,
                                          LPARAM lparam) noexcept;

  HWND main_hwnd_ = nullptr;
  bool main_hidden_ = false;
  std::filesystem::path root_;
  std::wstring user_data_dir_;
  std::shared_ptr<bool> alive_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  std::map<std::string, std::shared_ptr<Page>> pages_;
};

}  // namespace rapp

#endif  // RUNNER_CANVAS_CHANNEL_H_
