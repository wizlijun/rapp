#include "desktop_channel.h"

#include "dictation_channel.h"

#include <flutter/method_result_functions.h>
#include <flutter/standard_method_codec.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <wincodec.h>

#include <cmath>
#include <cstdint>
#include <cstring>
#include <limits>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace rapp {

namespace {

constexpr char kChannelName[] = "rapp/windows";
constexpr char kAttachChannelName[] = "rapp/attach";
constexpr size_t kMaxImageBytes = 64u * 1024u * 1024u;
constexpr size_t kMaxTextBytes = 256u * 1024u * 1024u;
constexpr int kClipboardRetries = 5;
constexpr DWORD kClipboardRetryDelayMs = 20;

template <typename T>
class ComPtr {
 public:
  ComPtr() = default;
  ~ComPtr() { Reset(); }
  ComPtr(const ComPtr&) = delete;
  ComPtr& operator=(const ComPtr&) = delete;

  T* Get() const { return ptr_; }
  T* operator->() const { return ptr_; }
  explicit operator bool() const { return ptr_ != nullptr; }
  T** Put() {
    Reset();
    return &ptr_;
  }
  void Reset() {
    if (ptr_ != nullptr) {
      ptr_->Release();
      ptr_ = nullptr;
    }
  }

 private:
  T* ptr_ = nullptr;
};

class ClipboardGuard {
 public:
  explicit ClipboardGuard(HWND hwnd) {
    for (int i = 0; i < kClipboardRetries; ++i) {
      if (::OpenClipboard(hwnd)) {
        open_ = true;
        return;
      }
      ::Sleep(kClipboardRetryDelayMs);
    }
  }
  ~ClipboardGuard() {
    if (open_) {
      ::CloseClipboard();
    }
  }
  ClipboardGuard(const ClipboardGuard&) = delete;
  ClipboardGuard& operator=(const ClipboardGuard&) = delete;

  bool is_open() const { return open_; }

 private:
  bool open_ = false;
};

std::string WideToUtf8(const wchar_t* wstr, size_t wlen) {
  if (wstr == nullptr || wlen == 0) {
    return {};
  }
  if (wlen > static_cast<size_t>(std::numeric_limits<int>::max())) {
    return {};
  }
  const int len = ::WideCharToMultiByte(CP_UTF8, 0, wstr,
                                        static_cast<int>(wlen), nullptr, 0,
                                        nullptr, nullptr);
  if (len <= 0) {
    return {};
  }
  std::string out(static_cast<size_t>(len), '\0');
  ::WideCharToMultiByte(CP_UTF8, 0, wstr, static_cast<int>(wlen), &out[0], len,
                        nullptr, nullptr);
  return out;
}

bool Utf8ToWide(const std::string& utf8, std::wstring* out) {
  if (utf8.empty()) {
    out->clear();
    return true;
  }
  if (utf8.size() > static_cast<size_t>(std::numeric_limits<int>::max())) {
    return false;
  }
  const int len = ::MultiByteToWideChar(
      CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()), nullptr, 0);
  if (len <= 0) {
    return false;
  }
  out->assign(static_cast<size_t>(len), L'\0');
  const int written = ::MultiByteToWideChar(
      CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()), &(*out)[0], len);
  return written == len;
}

std::vector<std::string> ExtractDropFiles(HDROP hdrop) {
  std::vector<std::string> paths;
  const UINT count = ::DragQueryFileW(hdrop, 0xFFFFFFFFu, nullptr, 0);
  paths.reserve(count);
  for (UINT i = 0; i < count; ++i) {
    const UINT chars = ::DragQueryFileW(hdrop, i, nullptr, 0);
    if (chars == 0) {
      continue;
    }
    std::wstring buf(static_cast<size_t>(chars) + 1, L'\0');
    const UINT copied = ::DragQueryFileW(hdrop, i, &buf[0], chars + 1);
    if (copied > 0) {
      paths.push_back(WideToUtf8(buf.data(), copied));
    }
  }
  return paths;
}

UINT PngClipboardFormat() {
  static const UINT fmt = ::RegisterClipboardFormatW(L"PNG");
  return fmt;
}

bool CopyStreamToVector(IStream* stream, std::vector<uint8_t>* out) {
  HGLOBAL hmem = nullptr;
  if (FAILED(::GetHGlobalFromStream(stream, &hmem)) || hmem == nullptr) {
    return false;
  }
  STATSTG stat = {};
  if (FAILED(stream->Stat(&stat, STATFLAG_NONAME))) {
    return false;
  }
  const uint64_t sz = stat.cbSize.QuadPart;
  if (sz == 0 || sz > kMaxImageBytes) {
    return false;
  }
  const void* ptr = ::GlobalLock(hmem);
  if (ptr == nullptr) {
    return false;
  }
  out->resize(static_cast<size_t>(sz));
  std::memcpy(out->data(), ptr, static_cast<size_t>(sz));
  ::GlobalUnlock(hmem);
  return true;
}

// Encodes a CF_DIB / CF_DIBV5 memory block into PNG bytes using WIC.
// Returns false if invalid or larger than kMaxImageBytes decoded.
bool DibToPng(const uint8_t* dib, size_t dib_size, std::vector<uint8_t>* png) {
  if (dib == nullptr || dib_size < sizeof(BITMAPINFOHEADER)) {
    return false;
  }
  BITMAPINFOHEADER bih = {};
  std::memcpy(&bih, dib, sizeof(BITMAPINFOHEADER));
  if (bih.biSize < sizeof(BITMAPINFOHEADER) || bih.biSize > dib_size) {
    return false;
  }
  if (bih.biWidth <= 0 || bih.biHeight == 0) {
    return false;
  }
  const uint64_t width = static_cast<uint64_t>(bih.biWidth);
  const uint64_t height = bih.biHeight < 0
                              ? static_cast<uint64_t>(-static_cast<int64_t>(bih.biHeight))
                              : static_cast<uint64_t>(bih.biHeight);
  if (width > 32768 || height > 32768 || width * height * 4u > kMaxImageBytes) {
    return false;
  }

  uint64_t palette_bytes = 0;
  if (bih.biClrUsed > 0) {
    palette_bytes = static_cast<uint64_t>(bih.biClrUsed) * 4u;
  } else if (bih.biBitCount <= 8) {
    palette_bytes = (1ull << bih.biBitCount) * 4u;
  } else if (bih.biSize == sizeof(BITMAPINFOHEADER) &&
             bih.biCompression == BI_BITFIELDS) {
    palette_bytes = 12u;
  }

  const uint64_t pixel_offset =
      sizeof(BITMAPFILEHEADER) + static_cast<uint64_t>(bih.biSize) +
      palette_bytes;
  const uint64_t total_size = sizeof(BITMAPFILEHEADER) + dib_size;
  if (pixel_offset > total_size ||
      total_size > std::numeric_limits<DWORD>::max()) {
    return false;
  }

  BITMAPFILEHEADER bfh = {};
  bfh.bfType = 0x4D42;  // "BM"
  bfh.bfSize = static_cast<DWORD>(total_size);
  bfh.bfOffBits = static_cast<DWORD>(pixel_offset);

  HGLOBAL bmp_mem = ::GlobalAlloc(GMEM_MOVEABLE, static_cast<SIZE_T>(total_size));
  if (bmp_mem == nullptr) {
    return false;
  }
  void* bmp_ptr = ::GlobalLock(bmp_mem);
  if (bmp_ptr == nullptr) {
    ::GlobalFree(bmp_mem);
    return false;
  }
  std::memcpy(bmp_ptr, &bfh, sizeof(BITMAPFILEHEADER));
  std::memcpy(static_cast<uint8_t*>(bmp_ptr) + sizeof(BITMAPFILEHEADER), dib,
              dib_size);
  ::GlobalUnlock(bmp_mem);

  ComPtr<IStream> in_stream;
  if (FAILED(::CreateStreamOnHGlobal(bmp_mem, TRUE, in_stream.Put()))) {
    ::GlobalFree(bmp_mem);
    return false;
  }

  ComPtr<IWICImagingFactory> factory;
  if (FAILED(::CoCreateInstance(CLSID_WICImagingFactory, nullptr,
                                CLSCTX_INPROC_SERVER,
                                IID_PPV_ARGS(factory.Put())))) {
    return false;
  }

  ComPtr<IWICBitmapDecoder> decoder;
  if (FAILED(factory->CreateDecoderFromStream(
          in_stream.Get(), nullptr, WICDecodeMetadataCacheOnDemand,
          decoder.Put()))) {
    return false;
  }

  ComPtr<IWICBitmapFrameDecode> frame;
  if (FAILED(decoder->GetFrame(0, frame.Put()))) {
    return false;
  }

  UINT fw = 0;
  UINT fh = 0;
  if (FAILED(frame->GetSize(&fw, &fh)) || fw == 0 || fh == 0 ||
      static_cast<uint64_t>(fw) * static_cast<uint64_t>(fh) * 4u >
          kMaxImageBytes) {
    return false;
  }

  ComPtr<IWICFormatConverter> converter;
  if (FAILED(factory->CreateFormatConverter(converter.Put()))) {
    return false;
  }
  if (FAILED(converter->Initialize(frame.Get(), GUID_WICPixelFormat32bppBGRA,
                                   WICBitmapDitherTypeNone, nullptr, 0.0,
                                   WICBitmapPaletteTypeCustom))) {
    return false;
  }

  ComPtr<IStream> out_stream;
  if (FAILED(::CreateStreamOnHGlobal(nullptr, TRUE, out_stream.Put()))) {
    return false;
  }
  ComPtr<IWICBitmapEncoder> encoder;
  if (FAILED(factory->CreateEncoder(GUID_ContainerFormatPng, nullptr,
                                    encoder.Put()))) {
    return false;
  }
  if (FAILED(encoder->Initialize(out_stream.Get(),
                                 WICBitmapEncoderNoCache))) {
    return false;
  }
  ComPtr<IWICBitmapFrameEncode> out_frame;
  if (FAILED(encoder->CreateNewFrame(out_frame.Put(), nullptr))) {
    return false;
  }
  if (FAILED(out_frame->Initialize(nullptr))) {
    return false;
  }
  if (FAILED(out_frame->SetSize(fw, fh))) {
    return false;
  }
  WICPixelFormatGUID fmt = GUID_WICPixelFormat32bppBGRA;
  if (FAILED(out_frame->SetPixelFormat(&fmt))) {
    return false;
  }
  if (FAILED(out_frame->WriteSource(converter.Get(), nullptr))) {
    return false;
  }
  if (FAILED(out_frame->Commit())) {
    return false;
  }
  if (FAILED(encoder->Commit())) {
    return false;
  }

  return CopyStreamToVector(out_stream.Get(), png);
}

// Decodes PNG bytes into a bottom-up 32bpp CF_DIB HGLOBAL for Windows apps.
HGLOBAL PngToDibGlobal(const std::vector<uint8_t>& png) {
  if (png.empty() || png.size() > kMaxImageBytes) {
    return nullptr;
  }
  HGLOBAL in_mem = ::GlobalAlloc(GMEM_MOVEABLE, png.size());
  if (in_mem == nullptr) {
    return nullptr;
  }
  void* in_ptr = ::GlobalLock(in_mem);
  if (in_ptr == nullptr) {
    ::GlobalFree(in_mem);
    return nullptr;
  }
  std::memcpy(in_ptr, png.data(), png.size());
  ::GlobalUnlock(in_mem);

  ComPtr<IStream> in_stream;
  if (FAILED(::CreateStreamOnHGlobal(in_mem, TRUE, in_stream.Put()))) {
    ::GlobalFree(in_mem);
    return nullptr;
  }

  ComPtr<IWICImagingFactory> factory;
  if (FAILED(::CoCreateInstance(CLSID_WICImagingFactory, nullptr,
                                CLSCTX_INPROC_SERVER,
                                IID_PPV_ARGS(factory.Put())))) {
    return nullptr;
  }

  ComPtr<IWICBitmapDecoder> decoder;
  if (FAILED(factory->CreateDecoderFromStream(
          in_stream.Get(), nullptr, WICDecodeMetadataCacheOnDemand,
          decoder.Put()))) {
    return nullptr;
  }

  ComPtr<IWICBitmapFrameDecode> frame;
  if (FAILED(decoder->GetFrame(0, frame.Put()))) {
    return nullptr;
  }

  UINT width = 0;
  UINT height = 0;
  if (FAILED(frame->GetSize(&width, &height)) || width == 0 || height == 0) {
    return nullptr;
  }
  const uint64_t stride = static_cast<uint64_t>(width) * 4u;
  const uint64_t pixel_bytes = stride * static_cast<uint64_t>(height);
  if (pixel_bytes > kMaxImageBytes) {
    return nullptr;
  }

  ComPtr<IWICFormatConverter> converter;
  if (FAILED(factory->CreateFormatConverter(converter.Put()))) {
    return nullptr;
  }
  if (FAILED(converter->Initialize(frame.Get(), GUID_WICPixelFormat32bppBGRA,
                                   WICBitmapDitherTypeNone, nullptr, 0.0,
                                   WICBitmapPaletteTypeCustom))) {
    return nullptr;
  }

  std::vector<uint8_t> top_down(static_cast<size_t>(pixel_bytes));
  if (FAILED(converter->CopyPixels(nullptr, static_cast<UINT>(stride),
                                   static_cast<UINT>(pixel_bytes),
                                   top_down.data()))) {
    return nullptr;
  }

  const size_t dib_size =
      sizeof(BITMAPINFOHEADER) + static_cast<size_t>(pixel_bytes);
  HGLOBAL hdib = ::GlobalAlloc(GMEM_MOVEABLE, dib_size);
  if (hdib == nullptr) {
    return nullptr;
  }
  auto* dst = static_cast<uint8_t*>(::GlobalLock(hdib));
  if (dst == nullptr) {
    ::GlobalFree(hdib);
    return nullptr;
  }

  BITMAPINFOHEADER bih = {};
  bih.biSize = sizeof(BITMAPINFOHEADER);
  bih.biWidth = static_cast<LONG>(width);
  bih.biHeight = static_cast<LONG>(height);  // bottom-up
  bih.biPlanes = 1;
  bih.biBitCount = 32;
  bih.biCompression = BI_RGB;
  bih.biSizeImage = static_cast<DWORD>(pixel_bytes);
  std::memcpy(dst, &bih, sizeof(BITMAPINFOHEADER));

  uint8_t* pixels = dst + sizeof(BITMAPINFOHEADER);
  for (UINT y = 0; y < height; ++y) {
    const uint8_t* src_row = top_down.data() + (height - 1u - y) * stride;
    std::memcpy(pixels + y * stride, src_row, static_cast<size_t>(stride));
  }
  ::GlobalUnlock(hdib);
  return hdib;
}

}  // namespace

class DesktopChannel::DropTarget final : public IDropTarget {
 public:
  DropTarget(HWND hwnd, DesktopChannel* owner) : hwnd_(hwnd), owner_(owner) {}

  void Detach() { owner_ = nullptr; }

  // IUnknown:
  HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid,
                                           void** ppv) override {
    if (ppv == nullptr) {
      return E_POINTER;
    }
    if (riid == IID_IUnknown || riid == IID_IDropTarget) {
      *ppv = static_cast<IDropTarget*>(this);
      AddRef();
      return S_OK;
    }
    *ppv = nullptr;
    return E_NOINTERFACE;
  }

  ULONG STDMETHODCALLTYPE AddRef() override {
    return static_cast<ULONG>(::InterlockedIncrement(&ref_count_));
  }

  ULONG STDMETHODCALLTYPE Release() override {
    const LONG count = ::InterlockedDecrement(&ref_count_);
    if (count == 0) {
      delete this;
    }
    return static_cast<ULONG>(count);
  }

  // IDropTarget:
  HRESULT STDMETHODCALLTYPE DragEnter(IDataObject* data_obj, DWORD /*grfKeyState*/,
                                      POINTL pt, DWORD* effect) override {
    accept_ = HasFiles(data_obj);
    has_last_pos_ = false;
    if (accept_ && owner_ != nullptr) {
      NotifyMove(pt);
    }
    if (effect != nullptr) {
      *effect = accept_ ? DROPEFFECT_COPY : DROPEFFECT_NONE;
    }
    return S_OK;
  }

  HRESULT STDMETHODCALLTYPE DragOver(DWORD /*grfKeyState*/, POINTL pt,
                                     DWORD* effect) override {
    if (accept_ && owner_ != nullptr) {
      NotifyMove(pt);
    }
    if (effect != nullptr) {
      *effect = accept_ ? DROPEFFECT_COPY : DROPEFFECT_NONE;
    }
    return S_OK;
  }

  HRESULT STDMETHODCALLTYPE DragLeave() override {
    if (accept_ && owner_ != nullptr) {
      owner_->OnDragEnd();
    }
    accept_ = false;
    has_last_pos_ = false;
    return S_OK;
  }

  HRESULT STDMETHODCALLTYPE Drop(IDataObject* data_obj, DWORD /*grfKeyState*/,
                                 POINTL pt, DWORD* effect) override {
    const bool was_accept = accept_;
    accept_ = false;
    has_last_pos_ = false;
    if (effect != nullptr) {
      *effect = DROPEFFECT_NONE;
    }
    if (owner_ == nullptr || data_obj == nullptr) {
      return S_OK;
    }
    FORMATETC fmt = {CF_HDROP, nullptr, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
    STGMEDIUM stg = {};
    if (FAILED(data_obj->GetData(&fmt, &stg))) {
      if (was_accept) {
        owner_->OnDragEnd();
      }
      return S_OK;
    }
    auto* hdrop = static_cast<HDROP>(stg.hGlobal);
    std::vector<std::string> paths = ExtractDropFiles(hdrop);
    ::ReleaseStgMedium(&stg);

    if (!paths.empty()) {
      double x = 0.0;
      double y = 0.0;
      if (PointToLogical(pt, &x, &y)) {
        owner_->OnDropFiles(paths, x, y);
        if (effect != nullptr) {
          *effect = DROPEFFECT_COPY;
        }
      } else if (was_accept) {
        owner_->OnDragEnd();
      }
    } else if (was_accept) {
      owner_->OnDragEnd();
    }
    return S_OK;
  }

 private:
  bool PointToLogical(POINTL pt, double* out_x, double* out_y) const {
    POINT client = {pt.x, pt.y};
    if (!::ScreenToClient(hwnd_, &client)) {
      return false;
    }
    UINT dpi = ::GetDpiForWindow(hwnd_);
    if (dpi == 0) {
      dpi = 96;
    }
    const double scale = static_cast<double>(dpi) / 96.0;
    *out_x = static_cast<double>(client.x) / scale;
    *out_y = static_cast<double>(client.y) / scale;
    return true;
  }

  void NotifyMove(POINTL pt) {
    double x = 0.0;
    double y = 0.0;
    if (!PointToLogical(pt, &x, &y)) {
      return;
    }
    if (has_last_pos_ && std::abs(x - last_x_) < 0.5 &&
        std::abs(y - last_y_) < 0.5) {
      return;
    }
    has_last_pos_ = true;
    last_x_ = x;
    last_y_ = y;
    owner_->OnDragMove(x, y);
  }

  static bool HasFiles(IDataObject* data_obj) {
    if (data_obj == nullptr) {
      return false;
    }
    FORMATETC fmt = {CF_HDROP, nullptr, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
    return data_obj->QueryGetData(&fmt) == S_OK;
  }

  LONG ref_count_ = 1;
  HWND hwnd_;
  DesktopChannel* owner_;
  bool accept_ = false;
  bool has_last_pos_ = false;
  double last_x_ = 0.0;
  double last_y_ = 0.0;
};

DesktopChannel::DesktopChannel(flutter::BinaryMessenger* messenger, HWND hwnd,
                               bool is_cm)
    : hwnd_(hwnd),
      is_cm_(is_cm),
      channel_(std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          messenger, kChannelName,
          &flutter::StandardMethodCodec::GetInstance())),
      attach_channel_(
          std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
              messenger, kAttachChannelName,
              &flutter::StandardMethodCodec::GetInstance())) {
  channel_->SetMethodCallHandler(
      [this](const auto& call, auto result) {
        HandleMethodCall(call, std::move(result));
      });
  if (hwnd_ != nullptr && !is_cm_) {
    drop_target_ = new DropTarget(hwnd_, this);
    if (SUCCEEDED(::RegisterDragDrop(hwnd_, drop_target_))) {
      drag_registered_ = true;
    } else {
      drop_target_->Detach();
      drop_target_->Release();
      drop_target_ = nullptr;
    }
  }
}

DesktopChannel::~DesktopChannel() {
  *alive_ = false;
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
  }
  if (drag_registered_ && hwnd_ != nullptr) {
    ::RevokeDragDrop(hwnd_);
    drag_registered_ = false;
  }
  if (drop_target_ != nullptr) {
    drop_target_->Detach();
    drop_target_->Release();
    drop_target_ = nullptr;
  }
}

void DesktopChannel::OnDragMove(double x, double y) {
  if (!attach_channel_) {
    return;
  }
  flutter::EncodableMap args;
  args[flutter::EncodableValue("x")] = flutter::EncodableValue(x);
  args[flutter::EncodableValue("y")] = flutter::EncodableValue(y);
  attach_channel_->InvokeMethod(
      "drag", std::make_unique<flutter::EncodableValue>(args));
}

void DesktopChannel::OnDragEnd() {
  if (!attach_channel_) {
    return;
  }
  attach_channel_->InvokeMethod("drag_end", nullptr);
}

void DesktopChannel::OnDropFiles(const std::vector<std::string>& paths,
                                 double x, double y) {
  if (attach_channel_) {
    flutter::EncodableList list;
    list.reserve(paths.size());
    for (const auto& p : paths) {
      list.emplace_back(p);
    }
    flutter::EncodableMap args;
    args[flutter::EncodableValue("paths")] = flutter::EncodableValue(list);
    args[flutter::EncodableValue("x")] = flutter::EncodableValue(x);
    args[flutter::EncodableValue("y")] = flutter::EncodableValue(y);

    auto alive = alive_;
    auto shared_paths = std::make_shared<std::vector<std::string>>(paths);
    auto handler = std::make_unique<
        flutter::MethodResultFunctions<flutter::EncodableValue>>(
        [this, alive, shared_paths, x,
         y](const flutter::EncodableValue* value) {
          if (!*alive) {
            return;
          }
          const auto* taken =
              value == nullptr ? nullptr : std::get_if<bool>(value);
          if (taken != nullptr && *taken) {
            return;
          }
          ForwardDropToSession(*shared_paths, x, y);
        },
        [this, alive, shared_paths, x, y](const std::string&,
                                          const std::string&,
                                          const flutter::EncodableValue*) {
          if (!*alive) {
            return;
          }
          ForwardDropToSession(*shared_paths, x, y);
        },
        [this, alive, shared_paths, x, y]() {
          if (!*alive) {
            return;
          }
          ForwardDropToSession(*shared_paths, x, y);
        });
    attach_channel_->InvokeMethod(
        "drop", std::make_unique<flutter::EncodableValue>(args),
        std::move(handler));
    return;
  }
  ForwardDropToSession(paths, x, y);
}

void DesktopChannel::ForwardDropToSession(const std::vector<std::string>& paths,
                                          double x, double y) {
  if (!channel_) {
    return;
  }
  flutter::EncodableList list;
  list.reserve(paths.size());
  for (const auto& p : paths) {
    list.emplace_back(p);
  }
  flutter::EncodableMap args;
  args[flutter::EncodableValue("paths")] = flutter::EncodableValue(list);
  args[flutter::EncodableValue("files")] = flutter::EncodableValue(list);
  args[flutter::EncodableValue("x")] = flutter::EncodableValue(x);
  args[flutter::EncodableValue("y")] = flutter::EncodableValue(y);
  channel_->InvokeMethod("drop_files",
                         std::make_unique<flutter::EncodableValue>(args));
}

void DesktopChannel::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();
  if (method == "init") {
    result->Success(flutter::EncodableValue(true));
    return;
  }
  if (method == "clipboard_read") {
    HandleClipboardRead(std::move(result));
    return;
  }
  if (method == "clipboard_write") {
    HandleClipboardWrite(call.arguments(), std::move(result));
    return;
  }
  if (method == "choose_files") {
    HandleChooseFiles(std::move(result));
    return;
  }
  if (method == "hide_window") {
    if (hwnd_ != nullptr) {
      ::ShowWindow(hwnd_, SW_HIDE);
    }
    result->Success();
    return;
  }
  if (method == "close_window") {
    if (hwnd_ != nullptr) {
      if (is_cm_) {
        ::DestroyWindow(hwnd_);
      } else {
        ::ShowWindow(hwnd_, SW_HIDE);
      }
    }
    result->Success();
    return;
  }
  result->NotImplemented();
}

void DesktopChannel::HandleClipboardRead(
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  ClipboardGuard clip(hwnd_);
  if (!clip.is_open()) {
    result->Success();
    return;
  }

  // 1. Files (CF_HDROP)
  if (::IsClipboardFormatAvailable(CF_HDROP)) {
    HANDLE h = ::GetClipboardData(CF_HDROP);
    if (h != nullptr) {
      auto* hdrop = static_cast<HDROP>(h);
      std::vector<std::string> paths = ExtractDropFiles(hdrop);
      if (!paths.empty()) {
        flutter::EncodableList files;
        files.reserve(paths.size());
        for (const auto& p : paths) {
          files.emplace_back(p);
        }
        flutter::EncodableMap out;
        out[flutter::EncodableValue("kind")] = flutter::EncodableValue("files");
        out[flutter::EncodableValue("files")] = flutter::EncodableValue(files);
        result->Success(flutter::EncodableValue(out));
        return;
      }
    }
  }

  // 2. Image: registered PNG format first, then CF_DIBV5 / CF_DIB -> PNG.
  const UINT png_fmt = PngClipboardFormat();
  if (png_fmt != 0 && ::IsClipboardFormatAvailable(png_fmt)) {
    HANDLE h = ::GetClipboardData(png_fmt);
    if (h != nullptr) {
      const SIZE_T sz = ::GlobalSize(h);
      if (sz > 0 && sz <= kMaxImageBytes) {
        const void* ptr = ::GlobalLock(h);
        if (ptr != nullptr) {
          std::vector<uint8_t> bytes(sz);
          std::memcpy(bytes.data(), ptr, sz);
          ::GlobalUnlock(h);
          flutter::EncodableMap out;
          out[flutter::EncodableValue("kind")] =
              flutter::EncodableValue("image");
          out[flutter::EncodableValue("uti")] =
              flutter::EncodableValue("public.png");
          out[flutter::EncodableValue("bytes")] =
              flutter::EncodableValue(bytes);
          result->Success(flutter::EncodableValue(out));
          return;
        }
      } else {
        // Oversized image: refuse without falling through to a huge DIB.
        result->Success();
        return;
      }
    }
  }

  for (UINT dib_fmt : {static_cast<UINT>(CF_DIBV5), static_cast<UINT>(CF_DIB)}) {
    if (!::IsClipboardFormatAvailable(dib_fmt)) {
      continue;
    }
    HANDLE h = ::GetClipboardData(dib_fmt);
    if (h == nullptr) {
      continue;
    }
    const SIZE_T sz = ::GlobalSize(h);
    if (sz < sizeof(BITMAPINFOHEADER) || sz > kMaxImageBytes + 4096) {
      result->Success();
      return;
    }
    const auto* ptr = static_cast<const uint8_t*>(::GlobalLock(h));
    if (ptr == nullptr) {
      continue;
    }
    std::vector<uint8_t> png;
    const bool ok = DibToPng(ptr, sz, &png);
    ::GlobalUnlock(h);
    if (ok && !png.empty()) {
      flutter::EncodableMap out;
      out[flutter::EncodableValue("kind")] = flutter::EncodableValue("image");
      out[flutter::EncodableValue("uti")] =
          flutter::EncodableValue("public.png");
      out[flutter::EncodableValue("bytes")] = flutter::EncodableValue(png);
      result->Success(flutter::EncodableValue(out));
      return;
    }
    // Image present but oversized or unsupported: refuse cleanly.
    result->Success();
    return;
  }

  // 3. Text (CF_UNICODETEXT)
  if (::IsClipboardFormatAvailable(CF_UNICODETEXT)) {
    HANDLE h = ::GetClipboardData(CF_UNICODETEXT);
    if (h != nullptr) {
      const SIZE_T bytes = ::GlobalSize(h);
      const auto* ptr = static_cast<const wchar_t*>(::GlobalLock(h));
      if (ptr != nullptr) {
        const size_t max_chars = bytes / sizeof(wchar_t);
        size_t len = 0;
        while (len < max_chars && ptr[len] != L'\0') {
          ++len;
        }
        std::string text = WideToUtf8(ptr, len);
        ::GlobalUnlock(h);
        if (text.size() <= kMaxTextBytes) {
          flutter::EncodableMap out;
          out[flutter::EncodableValue("kind")] =
              flutter::EncodableValue("text");
          out[flutter::EncodableValue("text")] = flutter::EncodableValue(text);
          result->Success(flutter::EncodableValue(out));
          return;
        }
      }
    }
  }

  // 4. Unknown or empty clipboard.
  result->Success();
}

void DesktopChannel::HandleClipboardWrite(
    const flutter::EncodableValue* args_val,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const auto* args =
      args_val == nullptr ? nullptr : std::get_if<flutter::EncodableMap>(args_val);
  if (args == nullptr) {
    result->Success(flutter::EncodableValue(false));
    return;
  }
  auto kit = args->find(flutter::EncodableValue("kind"));
  const auto* kind =
      kit == args->end() ? nullptr : std::get_if<std::string>(&kit->second);
  if (kind == nullptr) {
    result->Success(flutter::EncodableValue(false));
    return;
  }

  ClipboardGuard clip(hwnd_);
  if (!clip.is_open()) {
    result->Success(flutter::EncodableValue(false));
    return;
  }

  if (*kind == "text") {
    auto tit = args->find(flutter::EncodableValue("text"));
    const auto* text =
        tit == args->end() ? nullptr : std::get_if<std::string>(&tit->second);
    if (text == nullptr || text->size() > kMaxTextBytes) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    std::wstring wide;
    if (!Utf8ToWide(*text, &wide)) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    const size_t bytes = (wide.size() + 1) * sizeof(wchar_t);
    HGLOBAL hmem = ::GlobalAlloc(GMEM_MOVEABLE, bytes);
    if (hmem == nullptr) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    void* ptr = ::GlobalLock(hmem);
    if (ptr == nullptr) {
      ::GlobalFree(hmem);
      result->Success(flutter::EncodableValue(false));
      return;
    }
    std::memcpy(ptr, wide.c_str(), bytes);
    ::GlobalUnlock(hmem);
    ::EmptyClipboard();
    if (::SetClipboardData(CF_UNICODETEXT, hmem) == nullptr) {
      ::GlobalFree(hmem);
      result->Success(flutter::EncodableValue(false));
      return;
    }
    DictationChannel::NoteOwnClipboardChange();
    result->Success(flutter::EncodableValue(true));
    return;
  }

  if (*kind == "image") {
    auto bit = args->find(flutter::EncodableValue("bytes"));
    const auto* bytes =
        bit == args->end()
            ? nullptr
            : std::get_if<std::vector<uint8_t>>(&bit->second);
    if (bytes == nullptr || bytes->empty() || bytes->size() > kMaxImageBytes) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    HGLOBAL hdib = PngToDibGlobal(*bytes);
    HGLOBAL hpng = ::GlobalAlloc(GMEM_MOVEABLE, bytes->size());
    if (hpng != nullptr) {
      void* p = ::GlobalLock(hpng);
      if (p != nullptr) {
        std::memcpy(p, bytes->data(), bytes->size());
        ::GlobalUnlock(hpng);
      } else {
        ::GlobalFree(hpng);
        hpng = nullptr;
      }
    }
    if (hdib == nullptr && hpng == nullptr) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    ::EmptyClipboard();
    bool ok = false;
    const UINT png_fmt = PngClipboardFormat();
    if (hpng != nullptr && png_fmt != 0) {
      if (::SetClipboardData(png_fmt, hpng) != nullptr) {
        ok = true;
      } else {
        ::GlobalFree(hpng);
      }
    } else if (hpng != nullptr) {
      ::GlobalFree(hpng);
    }
    if (hdib != nullptr) {
      if (::SetClipboardData(CF_DIB, hdib) != nullptr) {
        ok = true;
      } else {
        ::GlobalFree(hdib);
      }
    }
    if (ok) {
      DictationChannel::NoteOwnClipboardChange();
    }
    result->Success(flutter::EncodableValue(ok));
    return;
  }

  if (*kind == "files") {
    auto fit = args->find(flutter::EncodableValue("files"));
    const auto* files =
        fit == args->end()
            ? nullptr
            : std::get_if<flutter::EncodableList>(&fit->second);
    if (files == nullptr || files->empty()) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    std::wstring payload;
    for (const auto& item : *files) {
      const auto* s = std::get_if<std::string>(&item);
      if (s == nullptr || s->empty()) {
        continue;
      }
      std::wstring w;
      if (!Utf8ToWide(*s, &w)) {
        result->Success(flutter::EncodableValue(false));
        return;
      }
      payload.append(w);
      payload.push_back(L'\0');
    }
    if (payload.empty()) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    payload.push_back(L'\0');  // double-NUL terminator

    const size_t total = sizeof(DROPFILES) + payload.size() * sizeof(wchar_t);
    HGLOBAL hdrop = ::GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total);
    if (hdrop == nullptr) {
      result->Success(flutter::EncodableValue(false));
      return;
    }
    auto* df = static_cast<DROPFILES*>(::GlobalLock(hdrop));
    if (df == nullptr) {
      ::GlobalFree(hdrop);
      result->Success(flutter::EncodableValue(false));
      return;
    }
    df->pFiles = sizeof(DROPFILES);
    df->fWide = TRUE;
    std::memcpy(reinterpret_cast<uint8_t*>(df) + sizeof(DROPFILES),
                payload.data(), payload.size() * sizeof(wchar_t));
    ::GlobalUnlock(hdrop);
    ::EmptyClipboard();
    if (::SetClipboardData(CF_HDROP, hdrop) == nullptr) {
      ::GlobalFree(hdrop);
      result->Success(flutter::EncodableValue(false));
      return;
    }
    DictationChannel::NoteOwnClipboardChange();
    result->Success(flutter::EncodableValue(true));
    return;
  }

  result->Success(flutter::EncodableValue(false));
}

void DesktopChannel::HandleChooseFiles(
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  flutter::EncodableList out;
  ComPtr<IFileOpenDialog> dialog;
  if (FAILED(::CoCreateInstance(CLSID_FileOpenDialog, nullptr,
                                CLSCTX_INPROC_SERVER,
                                IID_PPV_ARGS(dialog.Put())))) {
    result->Success(flutter::EncodableValue(out));
    return;
  }
  DWORD options = 0;
  if (SUCCEEDED(dialog->GetOptions(&options))) {
    dialog->SetOptions(options | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST |
                       FOS_PATHMUSTEXIST);
  }
  if (SUCCEEDED(dialog->Show(hwnd_))) {
    ComPtr<IShellItemArray> items;
    if (SUCCEEDED(dialog->GetResults(items.Put()))) {
      DWORD count = 0;
      if (SUCCEEDED(items->GetCount(&count))) {
        for (DWORD i = 0; i < count; ++i) {
          ComPtr<IShellItem> item;
          if (SUCCEEDED(items->GetItemAt(i, item.Put()))) {
            PWSTR path = nullptr;
            if (SUCCEEDED(item->GetDisplayName(SIGDN_FILESYSPATH, &path)) &&
                path != nullptr) {
              out.emplace_back(WideToUtf8(path, ::wcslen(path)));
              ::CoTaskMemFree(path);
            }
          }
        }
      }
    }
  }
  result->Success(flutter::EncodableValue(out));
}

}  // namespace rapp
