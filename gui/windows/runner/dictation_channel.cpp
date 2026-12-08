#include "dictation_channel.h"

#include <audiopolicy.h>
#include <mmdeviceapi.h>
#include <objbase.h>

#include <cwctype>
#include <string>
#include <vector>

namespace rapp {

namespace {

constexpr char kDictationChannelName[] = "rapp/dictation";
constexpr UINT kPollIntervalMs = 100;
constexpr size_t kMaxDictationTextBytes = 256 * 1024;

template <typename T>
class ComPtr {
 public:
  ComPtr() = default;
  ~ComPtr() { Reset(); }
  ComPtr(const ComPtr&) = delete;
  ComPtr& operator=(const ComPtr&) = delete;

  T** Put() {
    Reset();
    return &ptr_;
  }
  T* Get() const { return ptr_; }
  T* operator->() const { return ptr_; }
  explicit operator bool() const { return ptr_ != nullptr; }

  void Reset() {
    if (ptr_ != nullptr) {
      ptr_->Release();
      ptr_ = nullptr;
    }
  }

 private:
  T* ptr_ = nullptr;
};

double MonotonicSeconds() {
  return static_cast<double>(::GetTickCount64()) / 1000.0;
}

std::string WideToUtf8(const wchar_t* wide, int wide_len = -1) {
  if (wide == nullptr || (wide_len == 0)) {
    return {};
  }
  int len = ::WideCharToMultiByte(CP_UTF8, 0, wide, wide_len, nullptr, 0,
                                  nullptr, nullptr);
  if (len <= 0) {
    return {};
  }
  std::string out(static_cast<size_t>(len), '\0');
  ::WideCharToMultiByte(CP_UTF8, 0, wide, wide_len, out.data(), len, nullptr,
                        nullptr);
  if (wide_len == -1 && !out.empty() && out.back() == '\0') {
    out.pop_back();
  }
  return out;
}

std::string ProcessImagePathUtf8(DWORD pid) {
  if (pid == 0) {
    return {};
  }
  HANDLE proc = ::OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
  if (proc == nullptr) {
    return {};
  }
  wchar_t buf[MAX_PATH * 4];
  DWORD size = static_cast<DWORD>(std::size(buf));
  std::string out;
  if (::QueryFullProcessImageNameW(proc, 0, buf, &size) && size > 0) {
    out = WideToUtf8(buf, static_cast<int>(size));
  }
  ::CloseHandle(proc);
  return out;
}

std::string FileNameOf(const std::string& path) {
  const auto pos = path.find_last_of("\\/");
  return pos == std::string::npos ? path : path.substr(pos + 1);
}

bool IsClipboardOwnedBySelf() {
  HWND owner = ::GetClipboardOwner();
  if (owner == nullptr) {
    return false;
  }
  DWORD owner_pid = 0;
  ::GetWindowThreadProcessId(owner, &owner_pid);
  return owner_pid == ::GetCurrentProcessId();
}

bool IsClipboardConcealedOrIgnored() {
  static const UINT kExcludeMonitor =
      ::RegisterClipboardFormatW(L"ExcludeClipboardContentFromMonitorProcessing");
  static const UINT kViewerIgnore =
      ::RegisterClipboardFormatW(L"Clipboard Viewer Ignore");
  static const UINT kCanHistory =
      ::RegisterClipboardFormatW(L"CanIncludeInClipboardHistory");

  if ((kExcludeMonitor != 0 && ::IsClipboardFormatAvailable(kExcludeMonitor)) ||
      (kViewerIgnore != 0 && ::IsClipboardFormatAvailable(kViewerIgnore))) {
    return true;
  }
  if (kCanHistory != 0 && ::IsClipboardFormatAvailable(kCanHistory)) {
    HANDLE h = ::GetClipboardData(kCanHistory);
    if (h != nullptr) {
      const auto* val = static_cast<const DWORD*>(::GlobalLock(h));
      bool blocked = (val != nullptr && *val == 0);
      ::GlobalUnlock(h);
      if (blocked) {
        return true;
      }
    }
  }
  return false;
}

bool IsWhitespaceOnly(const std::string& s) {
  for (unsigned char c : s) {
    if (c != ' ' && c != '\t' && c != '\r' && c != '\n') {
      return false;
    }
  }
  return true;
}

}  // namespace

std::atomic<uint32_t> DictationChannel::last_own_seq_{0};

void DictationChannel::NoteOwnClipboardChange() {
  last_own_seq_.store(::GetClipboardSequenceNumber(), std::memory_order_relaxed);
}

DictationChannel::DictationChannel(flutter::BinaryMessenger* messenger, HWND hwnd)
    : hwnd_(hwnd) {
  channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      messenger, kDictationChannelName,
      &flutter::StandardMethodCodec::GetInstance());
  channel_->SetMethodCallHandler(
      [this](const auto& call, auto result) {
        HandleMethodCall(call, std::move(result));
      });
}

DictationChannel::~DictationChannel() {
  if (timer_running_ && hwnd_ != nullptr) {
    ::KillTimer(hwnd_, kDictationTimerId);
    timer_running_ = false;
  }
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
  }
}

void DictationChannel::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  if (call.method_name() == "enable") {
    const auto* on =
        call.arguments() == nullptr ? nullptr : std::get_if<bool>(call.arguments());
    if (on == nullptr) {
      result->NotImplemented();
      return;
    }
    SetEnabled(*on);
    result->Success();
    return;
  }
  result->NotImplemented();
}

void DictationChannel::SetEnabled(bool on) {
  if (on == enabled_) {
    return;
  }
  enabled_ = on;
  if (!on) {
    seen_apps_.clear();
  }
  RefreshFocus();
}

bool DictationChannel::IsWindowActive() const {
  if (hwnd_ == nullptr || !::IsWindowVisible(hwnd_) || ::IsIconic(hwnd_)) {
    return false;
  }
  HWND fg = ::GetForegroundWindow();
  return fg != nullptr && (fg == hwnd_ || ::IsChild(hwnd_, fg));
}

void DictationChannel::RefreshFocus() {
  const bool now = enabled_ && IsWindowActive();
  if (now != front_) {
    front_ = now;
    const uint32_t seq = ::GetClipboardSequenceNumber();
    clip_.Resume(now && IsDictationRecording(), seq);
    if (!now) {
      InvokeStop();
    }
  }
  const bool wanted = front_;
  if (wanted && !timer_running_ && hwnd_ != nullptr) {
    ::SetTimer(hwnd_, kDictationTimerId, kPollIntervalMs, nullptr);
    timer_running_ = true;
  } else if (!wanted && timer_running_ && hwnd_ != nullptr) {
    ::KillTimer(hwnd_, kDictationTimerId);
    timer_running_ = false;
  }
}

bool DictationChannel::IsDictationRecording() {
  ComPtr<IMMDeviceEnumerator> enumerator;
  HRESULT hr = ::CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr,
                                  CLSCTX_ALL, IID_PPV_ARGS(enumerator.Put()));
  if (FAILED(hr) || !enumerator) {
    return false;
  }
  ComPtr<IMMDeviceCollection> devices;
  hr = enumerator->EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE, devices.Put());
  if (FAILED(hr) || !devices) {
    return false;
  }
  UINT dev_count = 0;
  if (FAILED(devices->GetCount(&dev_count))) {
    return false;
  }

  bool active_found = false;
  for (UINT i = 0; i < dev_count; ++i) {
    ComPtr<IMMDevice> device;
    if (FAILED(devices->Item(i, device.Put())) || !device) {
      continue;
    }
    ComPtr<IAudioSessionManager2> mgr;
    if (FAILED(device->Activate(__uuidof(IAudioSessionManager2), CLSCTX_ALL,
                                nullptr, reinterpret_cast<void**>(mgr.Put()))) ||
        !mgr) {
      continue;
    }
    ComPtr<IAudioSessionEnumerator> sessions;
    if (FAILED(mgr->GetSessionEnumerator(sessions.Put())) || !sessions) {
      continue;
    }
    int count = 0;
    if (FAILED(sessions->GetCount(&count))) {
      continue;
    }
    for (int j = 0; j < count; ++j) {
      ComPtr<IAudioSessionControl> ctrl;
      if (FAILED(sessions->GetSession(j, ctrl.Put())) || !ctrl) {
        continue;
      }
      AudioSessionState state = AudioSessionStateInactive;
      if (FAILED(ctrl->GetState(&state)) || state != AudioSessionStateActive) {
        continue;
      }
      ComPtr<IAudioSessionControl2> ctrl2;
      if (FAILED(ctrl->QueryInterface(IID_PPV_ARGS(ctrl2.Put()))) || !ctrl2) {
        continue;
      }
      DWORD pid = 0;
      if (FAILED(ctrl2->GetProcessId(&pid)) || pid == 0) {
        continue;
      }
      const std::string path = ProcessImagePathUtf8(pid);
      if (IsDictationApp(path)) {
        const std::string name = FileNameOf(path);
        if (seen_apps_.insert(name).second) {
          InvokeLog("found " + name);
        }
        active_found = true;
      }
    }
  }
  return active_found;
}

void DictationChannel::OnTimer() {
  if (!enabled_) {
    RefreshFocus();
    return;
  }
  if (!IsWindowActive()) {
    RefreshFocus();
    return;
  }
  const double now = MonotonicSeconds();
  const bool recording = IsDictationRecording();
  const uint32_t seq = ::GetClipboardSequenceNumber();
  uint32_t own = last_own_seq_.load(std::memory_order_relaxed);
  if (IsClipboardOwnedBySelf()) {
    own = seq;
    last_own_seq_.store(seq, std::memory_order_relaxed);
  }
  const auto events = clip_.Tick(now, recording, seq, own);
  for (const auto& ev : events) {
    switch (ev.kind) {
      case DictationClip::EventKind::kStarted:
        InvokeStart(ev.id);
        break;
      case DictationClip::EventKind::kStopped:
        InvokeStop();
        break;
      case DictationClip::EventKind::kReady:
        ReadClipboardFor(ev.id, now);
        break;
      case DictationClip::EventKind::kExpired:
        InvokeDrop(ev.id, "no text came");
        break;
    }
  }
}

void DictationChannel::ReadClipboardFor(int id, double now) {
  if (!::OpenClipboard(hwnd_)) {
    // Another process briefly holds the clipboard (e.g. Doubao mid-write): retry within settle window.
    clip_.Refused(now, false);
    return;
  }

  const bool is_file = ::IsClipboardFormatAvailable(CF_HDROP) != FALSE;
  const bool concealed = IsClipboardConcealedOrIgnored();
  if (is_file || concealed) {
    ::CloseClipboard();
    clip_.Refused(now, true);
    return;
  }

  if (!::IsClipboardFormatAvailable(CF_UNICODETEXT)) {
    ::CloseClipboard();
    clip_.Refused(now, false);
    return;
  }

  std::string text;
  HANDLE h = ::GetClipboardData(CF_UNICODETEXT);
  if (h != nullptr) {
    const auto* wide = static_cast<const wchar_t*>(::GlobalLock(h));
    if (wide != nullptr) {
      text = WideToUtf8(wide);
      ::GlobalUnlock(h);
    }
  }
  ::CloseClipboard();

  clip_.Taken();
  if (text.empty() || text.size() > kMaxDictationTextBytes ||
      IsWhitespaceOnly(text)) {
    InvokeDrop(id, "empty or not allowed");
    return;
  }
  InvokeText(id, text);
}

void DictationChannel::InvokeStart(int id) {
  if (!channel_) return;
  flutter::EncodableMap args;
  args[flutter::EncodableValue("id")] = flutter::EncodableValue(id);
  channel_->InvokeMethod("start",
                         std::make_unique<flutter::EncodableValue>(std::move(args)));
}

void DictationChannel::InvokeStop() {
  if (!channel_) return;
  channel_->InvokeMethod("stop", nullptr);
}

void DictationChannel::InvokeText(int id, const std::string& text) {
  if (!channel_) return;
  flutter::EncodableMap args;
  args[flutter::EncodableValue("id")] = flutter::EncodableValue(id);
  args[flutter::EncodableValue("text")] = flutter::EncodableValue(text);
  channel_->InvokeMethod("text",
                         std::make_unique<flutter::EncodableValue>(std::move(args)));
}

void DictationChannel::InvokeDrop(int id, const std::string& why) {
  if (!channel_) return;
  flutter::EncodableMap args;
  args[flutter::EncodableValue("id")] = flutter::EncodableValue(id);
  args[flutter::EncodableValue("why")] = flutter::EncodableValue(why);
  channel_->InvokeMethod("drop",
                         std::make_unique<flutter::EncodableValue>(std::move(args)));
}

void DictationChannel::InvokeLog(const std::string& line) {
  if (!channel_) return;
  flutter::EncodableMap args;
  args[flutter::EncodableValue("line")] = flutter::EncodableValue(line);
  channel_->InvokeMethod("log",
                         std::make_unique<flutter::EncodableValue>(std::move(args)));
}

}  // namespace rapp
