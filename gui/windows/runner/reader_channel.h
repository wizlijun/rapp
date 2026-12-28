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
// reader is given (readerBeside, readerUpdate, readerPanel, readerMenu, readerNotes, readerGoTo, readerSection) and drops
// it with `readerClose`. The page tells `readerOpen` (rel), `pageUrl` (url), `readerPicked` (act, picked) and
// `readerFailed`. It loads nothing but its own files and the pictures of the document's directory
// (gui/desktop/reader_rules.h), and no host object or web message leads into the app.
class ReaderChannel {
 public:
  ReaderChannel(flutter::BinaryMessenger* messenger, HWND main_hwnd);
  ~ReaderChannel();

  ReaderChannel(const ReaderChannel&) = delete;
  ReaderChannel& operator=(const ReaderChannel&) = delete;

  // As CanvasChannel's: the main window moved, hid or came back (then after kReaderRestoreTimerId).
  void ParentMoved();
  void SetMainHidden(bool hidden);
  void OnRestoreTimer();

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

  static void EnsureWindowClassRegistered();
  static LRESULT CALLBACK HostWndProc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) noexcept;

  HWND main_hwnd_ = nullptr;
  bool main_hidden_ = false;
  std::filesystem::path root_;
  std::wstring user_data_dir_;
  std::shared_ptr<bool> alive_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  std::map<std::string, std::shared_ptr<Page>> pages_;
};

}  // namespace rapp

#endif  // RUNNER_READER_CHANNEL_H_
