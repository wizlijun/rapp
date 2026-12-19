#include "rapp_desktop.h"
#include "rapp_windows.h"
#include "rapp_candidates.h"
#include "rapp_secure_input.h"
#include "rapp_visibility.h"
#include "rapp_words.h"
#include <algorithm>
#include <cmath>
#include <cstring>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace {
constexpr size_t kLimit = 256 * 1024 * 1024;
struct Desktop {
  FlMethodChannel *channel;
  FlMethodChannel *system;
  FlMethodChannel *attach;
  // The app lock's `away` {why, on}: logind's LockedHint and PrepareForSleep.
  FlMethodChannel *lock;
  GDBusConnection *bus = nullptr;
  GCancellable *cancel = nullptr;
  guint sleep_watch = 0, locked_watch = 0;
  std::unique_ptr<rapp::Visibility> visibility;
  bool visible = true;
  GtkWindow *main;
  RappWindows *windows;
};
struct DropFallback {
  FlMethodChannel *channel;
  std::vector<std::string> paths;
};
void drop_reply_cb(GObject *source, GAsyncResult *res, gpointer user_data) {
  std::unique_ptr<DropFallback> fb(static_cast<DropFallback *>(user_data));
  g_autoptr(FlMethodResponse) response =
      fl_method_channel_invoke_method_finish(FL_METHOD_CHANNEL(source), res,
                                             nullptr);
  bool handled = false;
  if (response && FL_IS_METHOD_SUCCESS_RESPONSE(response)) {
    FlValue *val = fl_method_success_response_get_result(
        FL_METHOD_SUCCESS_RESPONSE(response));
    handled = val && fl_value_get_type(val) == FL_VALUE_TYPE_BOOL &&
              fl_value_get_bool(val);
  }
  if (!handled && !fb->paths.empty()) {
    g_autoptr(FlValue) args = fl_value_new_map();
    FlValue *files = fl_value_new_list();
    for (const auto &path : fb->paths) {
      fl_value_append_take(files, fl_value_new_string(path.c_str()));
    }
    fl_value_set_string_take(args, "files", files);
    fl_method_channel_invoke_method(fb->channel, "drop_files", args, nullptr,
                                    nullptr, nullptr);
  }
  g_object_unref(fb->channel);
}
FlValue *at(FlValue *m, const char *k) {
  return m && fl_value_get_type(m) == FL_VALUE_TYPE_MAP
             ? fl_value_lookup_string(m, k)
             : nullptr;
}
const char *str(FlValue *v, const char *fallback = "") {
  return v && fl_value_get_type(v) == FL_VALUE_TYPE_STRING
             ? fl_value_get_string(v)
             : fallback;
}
void put(FlValue *m, const char *k, FlValue *v) {
  fl_value_set_string_take(m, k, v);
}
void success(FlMethodCall *call, FlValue *v = nullptr) {
  fl_method_call_respond_success(call, v, nullptr);
}
// The code stays "desktop"; [reason] is a fixed English key Dart can tell errors apart by (details), and
// the message follows the app's language.
void failure(FlMethodCall *call, const char *reason, rapp::Word message) {
  g_autoptr(FlValue) details = fl_value_new_string(reason);
  fl_method_call_respond_error(call, "desktop", rapp::word(message), details, nullptr);
}
std::string mime(const std::string &uti) {
  if (uti == "public.png")
    return "image/png";
  if (uti == "public.tiff")
    return "image/tiff";
  if (uti == "com.adobe.pdf")
    return "application/pdf";
  if (uti == "public.html")
    return "text/html";
  if (uti == "public.rtf")
    return "text/rtf";
  if (uti == "public.utf8-plain-text")
    return "text/plain;charset=utf-8";
  return uti;
}
std::string uti(const std::string &type) {
  if (type == "image/png")
    return "public.png";
  if (type == "image/tiff")
    return "public.tiff";
  if (type == "application/pdf")
    return "com.adobe.pdf";
  if (type == "text/html")
    return "public.html";
  if (type == "text/rtf" || type == "application/rtf")
    return "public.rtf";
  return type;
}
struct Clip {
  std::vector<guint8> bytes;
  std::string type;
};
void clip_get(GtkClipboard *, GtkSelectionData *selection, guint,
              gpointer data) {
  auto *c = static_cast<Clip *>(data);
  gtk_selection_data_set(selection, gtk_selection_data_get_target(selection), 8,
                         c->bytes.data(), c->bytes.size());
}
void clip_clear(GtkClipboard *, gpointer data) {
  delete static_cast<Clip *>(data);
}
void read_clip(FlMethodCall *call) {
  GtkClipboard *cb = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
  g_autoptr(FlValue) result = fl_value_new_map();
  gchar **uris = gtk_clipboard_wait_for_uris(cb);
  if (uris) {
    FlValue *files = fl_value_new_list();
    for (int i = 0; uris[i]; i++) {
      gchar *path = g_filename_from_uri(uris[i], nullptr, nullptr);
      if (path) {
        fl_value_append_take(files, fl_value_new_string(path));
        g_free(path);
      }
    }
    g_strfreev(uris);
    put(result, "kind", fl_value_new_string("files"));
    put(result, "files", files);
    return success(call, result);
  }
  GdkPixbuf *img = gtk_clipboard_wait_for_image(cb);
  if (img) {
    gchar *bytes = nullptr;
    gsize n = 0;
    gboolean ok =
        gdk_pixbuf_save_to_buffer(img, &bytes, &n, "png", nullptr, nullptr);
    g_object_unref(img);
    if (!ok || n > kLimit) {
      g_free(bytes);
      return failure(call, "image_unreadable", rapp::Word::errImage);
    }
    put(result, "kind", fl_value_new_string("image"));
    put(result, "uti", fl_value_new_string("public.png"));
    put(result, "bytes",
        fl_value_new_uint8_list(reinterpret_cast<guint8 *>(bytes), n));
    g_free(bytes);
    return success(call, result);
  }
  gchar *text = gtk_clipboard_wait_for_text(cb);
  if (text) {
    if (strlen(text) > kLimit) {
      g_free(text);
      return failure(call, "text_too_large", rapp::Word::errText);
    }
    put(result, "kind", fl_value_new_string("text"));
    put(result, "text", fl_value_new_string(text));
    g_free(text);
    return success(call, result);
  }
  GdkAtom *targets = nullptr;
  gint n = 0;
  if (gtk_clipboard_wait_for_targets(cb, &targets, &n)) {
    for (int i = 0; i < n; i++) {
      gchar *name = gdk_atom_name(targets[i]);
      std::string type = name ? name : "";
      g_free(name);
      if (type == "TARGETS" || type == "TIMESTAMP" || type == "MULTIPLE" ||
          type == "SAVE_TARGETS" || type.empty())
        continue;
      GtkSelectionData *data = gtk_clipboard_wait_for_contents(cb, targets[i]);
      if (!data)
        continue;
      gint size = gtk_selection_data_get_length(data);
      if (size >= 0 && static_cast<size_t>(size) <= kLimit) {
        put(result, "kind", fl_value_new_string("data"));
        put(result, "uti", fl_value_new_string(uti(type).c_str()));
        put(result, "bytes",
            fl_value_new_uint8_list(gtk_selection_data_get_data(data), size));
        gtk_selection_data_free(data);
        g_free(targets);
        return success(call, result);
      }
      gtk_selection_data_free(data);
    }
    g_free(targets);
  }
  success(call);
}
void write_clip(FlMethodCall *call, FlValue *args) {
  GtkClipboard *cb = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
  std::string kind = str(at(args, "kind"));
  if (kind == "text") {
    gtk_clipboard_set_text(cb, str(at(args, "text")), -1);
  } else {
    auto *c = new Clip();
    if (kind == "files") {
      FlValue *files = at(args, "files");
      std::string urls;
      if (!files || fl_value_get_type(files) != FL_VALUE_TYPE_LIST) {
        delete c;
        return failure(call, "bad_file_list", rapp::Word::errFileList);
      }
      for (size_t i = 0; i < fl_value_get_length(files); i++) {
        gchar *uri = g_filename_to_uri(str(fl_value_get_list_value(files, i)),
                                       nullptr, nullptr);
        if (!uri) {
          delete c;
          return failure(call, "bad_file_path", rapp::Word::errFilePath);
        }
        urls += uri;
        urls += "\r\n";
        g_free(uri);
      }
      c->type = "text/uri-list";
      c->bytes.assign(urls.begin(), urls.end());
    } else {
      FlValue *b = at(args, "bytes");
      if (!b || fl_value_get_type(b) != FL_VALUE_TYPE_UINT8_LIST ||
          fl_value_get_length(b) > kLimit) {
        delete c;
        return failure(call, "bad_clipboard_data", rapp::Word::errClipData);
      }
      c->type = kind == "image"
                    ? "image/png"
                    : mime(str(at(args, "uti"), "application/octet-stream"));
      const auto *bytes = fl_value_get_uint8_list(b);
      c->bytes.assign(bytes, bytes + fl_value_get_length(b));
    }
    GtkTargetEntry target{const_cast<gchar *>(c->type.c_str()), 0, 0};
    if (!gtk_clipboard_set_with_data(cb, &target, 1, clip_get, clip_clear, c)) {
      delete c;
      return failure(call, "clipboard_write_failed", rapp::Word::errClipWrite);
    }
    gtk_clipboard_set_can_store(cb, nullptr, 0);
  }
  g_autoptr(FlValue) yes = fl_value_new_bool(true);
  success(call, yes);
}
void choose(Desktop *d, FlMethodCall *call) {
  auto *parent =
      gtk_application_get_active_window(gtk_window_get_application(d->main));
  auto *chooser =
      gtk_file_chooser_native_new(rapp::word(rapp::Word::chooserTitle),
                                  parent ? parent : d->main,
                                  GTK_FILE_CHOOSER_ACTION_OPEN,
                                  rapp::word(rapp::Word::chooserAdd),
                                  rapp::word(rapp::Word::cancel));
  gtk_file_chooser_set_select_multiple(GTK_FILE_CHOOSER(chooser), TRUE);
  g_object_ref(call);
  g_signal_connect(
      chooser, "response",
      G_CALLBACK(+[](GtkNativeDialog *dialog, gint response, gpointer data) {
        auto *pending = FL_METHOD_CALL(data);
        g_autoptr(FlValue) paths = fl_value_new_list();
        if (response == GTK_RESPONSE_ACCEPT) {
          GSList *names =
              gtk_file_chooser_get_filenames(GTK_FILE_CHOOSER(dialog));
          for (GSList *n = names; n; n = n->next)
            fl_value_append_take(
                paths, fl_value_new_string(static_cast<char *>(n->data)));
          g_slist_free_full(names, g_free);
        }
        success(pending, paths);
        g_object_unref(pending);
        g_object_unref(dialog);
      }),
      call);
  gtk_native_dialog_show(GTK_NATIVE_DIALOG(chooser));
}
void method(FlMethodChannel *, FlMethodCall *call, gpointer data) {
  auto *d = static_cast<Desktop *>(data);
  const std::string name = fl_method_call_get_name(call);
  FlValue *args = fl_method_call_get_args(call);
  if (name == "hide_window") {
    // Platform messages can run inside Flutter's synchronous frame wait, nested
    // within a GTK draw. Unmapping here would destroy the Wayland surface that
    // GDK is still drawing into. Wait for the outer GTK loop instead.
    g_idle_add_full(G_PRIORITY_DEFAULT_IDLE, +[](gpointer window) -> gboolean {
      gtk_widget_hide(GTK_WIDGET(window));
      return G_SOURCE_REMOVE;
    }, g_object_ref(d->main), g_object_unref);
    return success(call);
  }
  if (name == "close_window") {
    // Reuse a hidden connection manager while the main GUI is alive. Destroying
    // and recreating a Flutter implicit view in the shared process can leave
    // GDK drawing with an invalid EGL context. A CM-only process can quit.
    g_idle_add_full(G_PRIORITY_DEFAULT_IDLE, +[](gpointer window) -> gboolean {
      auto *app = gtk_window_get_application(GTK_WINDOW(window));
      if (app && g_list_length(gtk_application_get_windows(app)) == 1) {
        g_application_quit(G_APPLICATION(app));
      } else {
        gtk_widget_hide(GTK_WIDGET(window));
      }
      return G_SOURCE_REMOVE;
    }, g_object_ref(d->main), g_object_unref);
    return success(call);
  }
  if (name == "clipboard_read")
    return read_clip(call);
  if (name == "clipboard_write")
    return write_clip(call, args);
  if (name == "choose_files")
    return choose(d, call);
  if (name == "init") {
    g_autoptr(FlValue) value = fl_value_new_bool(true);
    return success(call, value);
  }
  if (rapp_windows_method(d->windows, call))
    return;
  fl_method_call_respond_not_implemented(call, nullptr);
}
void away(Desktop *d, const char *why, bool on) {
  g_autoptr(FlValue) args = fl_value_new_map();
  put(args, "why", fl_value_new_string(why));
  put(args, "on", fl_value_new_bool(on));
  fl_method_channel_invoke_method(d->lock, "away", args, nullptr, nullptr,
                                  nullptr);
}
// The system side of the app lock's away (spec §5): this session's screen
// locked (logind's LockedHint) and the system about to sleep. All async, so
// startup never waits on D-Bus; without logind nothing is watched, and the
// lock's own wall-clock check still sees a sleep. [cancel] stops a reply that
// comes after the window is gone.
void on_session(GObject *source, GAsyncResult *res, gpointer p) {
  g_autoptr(GVariant) session = g_dbus_connection_call_finish(
      G_DBUS_CONNECTION(source), res, nullptr);
  if (!session) // logind's error, or cancelled: then [p] may be gone
    return;
  auto *d = static_cast<Desktop *>(p);
  const gchar *path = nullptr;
  g_variant_get(session, "(&o)", &path);
  d->locked_watch = g_dbus_connection_signal_subscribe(
      d->bus, "org.freedesktop.login1", "org.freedesktop.DBus.Properties",
      "PropertiesChanged", path, "org.freedesktop.login1.Session",
      G_DBUS_SIGNAL_FLAGS_NONE,
      +[](GDBusConnection *, const gchar *, const gchar *, const gchar *,
          const gchar *, GVariant *params, gpointer p) {
        if (!g_variant_is_of_type(params, G_VARIANT_TYPE("(sa{sv}as)")))
          return;
        g_autoptr(GVariant) changed = g_variant_get_child_value(params, 1);
        gboolean locked = FALSE;
        if (g_variant_lookup(changed, "LockedHint", "b", &locked))
          away(static_cast<Desktop *>(p), "screen", locked);
      },
      d, nullptr);
}
void on_bus(GObject *, GAsyncResult *res, gpointer p) {
  GDBusConnection *bus = g_bus_get_finish(res, nullptr);
  if (!bus) // no system bus, or cancelled: then [p] may be gone
    return;
  auto *d = static_cast<Desktop *>(p);
  d->bus = bus;
  d->sleep_watch = g_dbus_connection_signal_subscribe(
      bus, "org.freedesktop.login1", "org.freedesktop.login1.Manager",
      "PrepareForSleep", "/org/freedesktop/login1", nullptr,
      G_DBUS_SIGNAL_FLAGS_NONE,
      +[](GDBusConnection *, const gchar *, const gchar *, const gchar *,
          const gchar *, GVariant *params, gpointer p) {
        gboolean on = FALSE;
        if (g_variant_is_of_type(params, G_VARIANT_TYPE("(b)")))
          g_variant_get(params, "(b)", &on);
        away(static_cast<Desktop *>(p), "sleep", on);
      },
      d, nullptr);
  g_dbus_connection_call(bus, "org.freedesktop.login1",
                         "/org/freedesktop/login1",
                         "org.freedesktop.login1.Manager", "GetSession",
                         g_variant_new("(s)", "auto"), G_VARIANT_TYPE("(o)"),
                         G_DBUS_CALL_FLAGS_NONE, -1, d->cancel, on_session, d);
}
void watch_logind(Desktop *d) {
  d->cancel = g_cancellable_new();
  g_bus_get(G_BUS_TYPE_SYSTEM, d->cancel, on_bus, d);
}
} // namespace
void rapp_desktop_register(FlView *view, GtkWindow *window) {
  auto *d = new Desktop();
  d->main = window;
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  d->channel = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)), "rapp/linux",
      FL_METHOD_CODEC(codec));
  d->system = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)), "rapp/system",
      FL_METHOD_CODEC(codec));
  d->attach = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)), "rapp/attach",
      FL_METHOD_CODEC(codec));
  d->lock = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)),
      "rapp/system_lock", FL_METHOD_CODEC(codec));
  watch_logind(d);
  d->visibility = std::make_unique<rapp::Visibility>(GTK_WIDGET(window), [d] {
    const bool visible = d->visibility->visible();
    if (d->visible == visible) return;
    d->visible = visible;
    g_autoptr(FlValue) value = fl_value_new_bool(visible);
    fl_method_channel_invoke_method(d->system, "visible", value, nullptr, nullptr, nullptr);
  });
  rapp::register_flutter_candidates(fl_engine_get_binary_messenger(fl_view_get_engine(view)), GTK_WIDGET(view), window);
  rapp::register_secure_input(fl_engine_get_binary_messenger(fl_view_get_engine(view)), GTK_WIDGET(view));
  d->windows = rapp_windows_new(d->channel, window);
  fl_method_channel_set_method_call_handler(d->channel, method, d, nullptr);
  GtkTargetEntry targets[] = {{const_cast<char *>("text/uri-list"), 0, 0}};
  gtk_drag_dest_set(GTK_WIDGET(view), GTK_DEST_DEFAULT_ALL, targets, 1,
                    GDK_ACTION_COPY);
  g_signal_connect(
      view, "drag-motion",
      reinterpret_cast<GCallback>(+[](GtkWidget *, GdkDragContext *, gint x,
                                      gint y, guint, gpointer p) -> gboolean {
        auto *d = static_cast<Desktop *>(p);
        g_autoptr(FlValue) args = fl_value_new_map();
        put(args, "x", fl_value_new_float(static_cast<double>(x)));
        put(args, "y", fl_value_new_float(static_cast<double>(y)));
        fl_method_channel_invoke_method(d->attach, "drag", args, nullptr,
                                        nullptr, nullptr);
        return FALSE;
      }),
      d);
  g_signal_connect(
      view, "drag-leave",
      reinterpret_cast<GCallback>(
          +[](GtkWidget *, GdkDragContext *, guint, gpointer p) {
            auto *d = static_cast<Desktop *>(p);
            fl_method_channel_invoke_method(d->attach, "drag_end", nullptr,
                                            nullptr, nullptr, nullptr);
          }),
      d);
  g_signal_connect(
      view, "drag-data-received",
      reinterpret_cast<GCallback>(+[](GtkWidget *, GdkDragContext *context,
                                      gint x, gint y,
                                      GtkSelectionData *selection, guint,
                                      guint time, gpointer p) {
        auto *d = static_cast<Desktop *>(p);
        std::vector<std::string> paths;
        gchar **uris = gtk_selection_data_get_uris(selection);
        if (uris) {
          for (int i = 0; uris[i]; i++) {
            gchar *path = g_filename_from_uri(uris[i], nullptr, nullptr);
            if (path) {
              paths.emplace_back(path);
              g_free(path);
            }
          }
          g_strfreev(uris);
        }
        bool ok = !paths.empty();
        if (ok) {
          g_autoptr(FlValue) args = fl_value_new_map();
          FlValue *list = fl_value_new_list();
          for (const auto &path : paths) {
            fl_value_append_take(list, fl_value_new_string(path.c_str()));
          }
          put(args, "x", fl_value_new_float(static_cast<double>(x)));
          put(args, "y", fl_value_new_float(static_cast<double>(y)));
          put(args, "paths", list);
          auto *fb = new DropFallback{
              FL_METHOD_CHANNEL(g_object_ref(d->channel)), std::move(paths)};
          fl_method_channel_invoke_method(d->attach, "drop", args, nullptr,
                                          drop_reply_cb, fb);
        }
        gtk_drag_finish(context, ok, FALSE, time);
      }),
      d);
  g_object_set_data_full(
      G_OBJECT(view), "rapp-desktop", d, +[](gpointer p) {
        auto *d = static_cast<Desktop *>(p);
        d->visibility.reset();
        g_cancellable_cancel(d->cancel);
        g_object_unref(d->cancel);
        if (d->bus) {
          if (d->sleep_watch)
            g_dbus_connection_signal_unsubscribe(d->bus, d->sleep_watch);
          if (d->locked_watch)
            g_dbus_connection_signal_unsubscribe(d->bus, d->locked_watch);
          g_object_unref(d->bus);
        }
        g_object_unref(d->lock);
        g_object_unref(d->attach);
        g_object_unref(d->system);
        rapp_windows_free(d->windows);
        g_object_unref(d->channel);
        delete d;
      });
}
