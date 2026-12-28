#ifndef RUNNER_READER_CHANNEL_H_
#define RUNNER_READER_CHANNEL_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>

#include <filesystem>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace rapp {

constexpr UINT_PTR kReaderRestoreTimerId = 0x5351;

// The reader on Windows (SF-261228-01): the page a phone's reader is (gui/assets/pages/reader) in WebView2, over the
// MethodChannel `rapp/reader`. Dart makes one with `readerCreate` (id, path, doc or compare, theme) and places it with
// `readerFrame` (a child window over Flutter, as the canvas's: gui/lib/canvas/canvas_hole.dart); it gives it what iOS's
// reader is given (readerBeside, readerUpdate, readerPanel, readerMenu, readerNotes, readerGoTo, readerSection), gives
// it the keyboard with `readerFocus` (back) and drops it with `readerClose`. The page tells `readerOpen` (rel),
// `pageUrl` (url), `readerPicked` (act, picked), `readerFailed`, `readerFocused` (it has the keyboard) and
// `readerFocusOut` (forward: Tab went past its end, and the keyboard is Flutter's again). It loads nothing but its own files and the pictures of the document's directory
// (gui/desktop/reader_rules.h), and no host object or web message leads into the app.
class ReaderChannel {
 public:
  // [view_hwnd]: Flutter's view, which the keyboard goes back to when Tab leaves a page.
  ReaderChannel(flutter::BinaryMessenger* messenger, HWND main_hwnd, HWND view_hwnd);
  ~ReaderChannel();

  ReaderChannel(const ReaderChannel&) = delete;
  ReaderChannel& operator=(const ReaderChannel&) = delete;

  // As CanvasChannel's: the main window moved, hid or came back (then after kReaderRestoreTimerId).
  void ParentMoved();
  void SetMainHidden(bool hidden);
  void OnRestoreTimer();
  // The main window's WM_ACTIVATE (its LOWORD): a page that had the keyboard when the window went to the back gets it
  // again when the window comes back.
  void OnActivate(UINT state);

 private:
  struct Page;

  void HandleMethodCall(const flutter::MethodCall<flutter::EncodableValue>& call,
                        std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);
  void HandleCreate(const flutter::EncodableMap* args,
                    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);
  void HandleFrame(const std::shared_ptr<Page>& page, const flutter::EncodableMap* args);
  void StartWebView(const std::shared_ptr<Page>& page);
  void ApplyFrame(const std::shared_ptr<Page>& page);
  void ApplyBackground(const std::shared_ptr<Page>& page);
  void Give(const std::shared_ptr<Page>& page);
  void Run(const std::shared_ptr<Page>& page, const std::string& script);
  void Pick(const std::shared_ptr<Page>& page, const std::string& act);
  void DestroyPage(const std::shared_ptr<Page>& page);
  void Tell(const std::string& method, const std::string& id, flutter::EncodableMap more = {});
  // The keyboard back to Flutter's view: Tab went out of a page.
  void FocusFlutter();

  static void EnsureWindowClassRegistered();
  static LRESULT CALLBACK HostWndProc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) noexcept;

  HWND main_hwnd_ = nullptr;
  HWND view_hwnd_ = nullptr;
  std::string keyboard_page_;
  bool main_hidden_ = false;
  std::filesystem::path root_;
  std::wstring user_data_dir_;
  std::shared_ptr<bool> alive_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  std::map<std::string, std::shared_ptr<Page>> pages_;
};

}  // namespace rapp

#endif  // RUNNER_READER_CHANNEL_H_
