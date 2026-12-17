// Loads librapp_canvas.so (WebKitGTK) on demand so rApp starts normally when
// webkit2gtk-4.1 is not installed; without it, `create` answers with
// `event {id, what: failed, why: runtime}` so the canvas page tells the user
// how to install it (canvas plan D, Task 8, DD8).
#include "rapp_canvas.h"

#include <cstdio>
#include <dlfcn.h>
#include <filesystem>
#include <string>

namespace {

using RegisterFn = void (*)(FlBinaryMessenger *, GtkOverlay *, GtkWindow *);

struct FallbackCanvas {
  FlMethodChannel *channel = nullptr;
};

std::string canvas_lib_path() {
  if (const char *env = g_getenv("RAPP_CANVAS_LIB"); env && *env) {
    return env;
  }
  std::error_code ec;
  auto exe = std::filesystem::read_symlink("/proc/self/exe", ec);
  if (ec || exe.empty()) return "lib/librapp_canvas.so";
  return (exe.parent_path() / "lib" / "librapp_canvas.so").string();
}

const char *arg_str(FlValue *map, const char *key) {
  if (!map || fl_value_get_type(map) != FL_VALUE_TYPE_MAP) return nullptr;
  FlValue *v = fl_value_lookup_string(map, key);
  if (!v || fl_value_get_type(v) != FL_VALUE_TYPE_STRING) return nullptr;
  return fl_value_get_string(v);
}

void fallback_call(FlMethodChannel *, FlMethodCall *call, gpointer user_data) {
  auto *fb = static_cast<FallbackCanvas *>(user_data);
  const char *method = fl_method_call_get_name(call);
  FlValue *args = fl_method_call_get_args(call);
  fl_method_call_respond_success(call, nullptr, nullptr);
  if (g_strcmp0(method, "create") == 0) {
    const char *id = arg_str(args, "id");
    if (id && *id) {
      g_autoptr(FlValue) ev = fl_value_new_map();
      fl_value_set_string_take(ev, "id", fl_value_new_string(id));
      fl_value_set_string_take(ev, "what", fl_value_new_string("failed"));
      fl_value_set_string_take(ev, "why", fl_value_new_string("runtime"));
      fl_method_channel_invoke_method(fb->channel, "event", ev, nullptr,
                                      nullptr, nullptr);
    }
  }
}

void fallback_free(gpointer p) {
  auto *fb = static_cast<FallbackCanvas *>(p);
  if (fb->channel) {
    fl_method_channel_set_method_call_handler(fb->channel, nullptr, nullptr,
                                              nullptr);
    g_object_unref(fb->channel);
  }
  delete fb;
}

}  // namespace

void rapp_canvas_register(FlBinaryMessenger *messenger, GtkOverlay *overlay,
                          GtkWindow *main) {
  const std::string path = canvas_lib_path();
  dlerror();
  void *handle = dlopen(path.c_str(), RTLD_NOW | RTLD_LOCAL);
  if (handle) {
    dlerror();
    auto fn = reinterpret_cast<RegisterFn>(
        dlsym(handle, "rapp_canvas_web_register"));
    if (fn) {
      fn(messenger, overlay, main);
      return;
    }
  }
  const char *err = dlerror();
  std::fprintf(stderr, "rapp canvas: %s\n",
               err ? err : "failed to load librapp_canvas.so");

  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  auto *fb = new FallbackCanvas();
  fb->channel = fl_method_channel_new(messenger, "rapp/canvas",
                                      FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(fb->channel, fallback_call, fb,
                                            nullptr);
  g_object_set_data_full(G_OBJECT(main), "rapp-canvas", fb, fallback_free);
}
