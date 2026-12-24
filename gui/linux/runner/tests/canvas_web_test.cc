// Native WebKitGTK canvas shell tests (canvas plan D, Tasks 8-9).
#include "canvas/rapp_canvas_web.h"
#include "canvas_rules.h"
#include "rapp_canvas.h"

#include <cassert>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <dlfcn.h>
#include <fstream>
#include <functional>
#include <sstream>
#include <string>
#include <vector>

namespace {

struct RecordedEvent {
  std::string id;
  std::string what;
  std::string url;
  std::string why;
  bool has_xy;
  double x;
  double y;
  bool cancel;
};

std::vector<RecordedEvent> g_events;

double vnum(FlValue *map, const char *key, bool *has) {
  FlValue *v = (map && fl_value_get_type(map) == FL_VALUE_TYPE_MAP)
                   ? fl_value_lookup_string(map, key)
                   : nullptr;
  if (v && fl_value_get_type(v) == FL_VALUE_TYPE_FLOAT) {
    *has = true;
    return fl_value_get_float(v);
  }
  if (v && fl_value_get_type(v) == FL_VALUE_TYPE_INT) {
    *has = true;
    return static_cast<double>(fl_value_get_int(v));
  }
  return 0;
}

bool vbool(FlValue *map, const char *key) {
  FlValue *v = (map && fl_value_get_type(map) == FL_VALUE_TYPE_MAP)
                   ? fl_value_lookup_string(map, key)
                   : nullptr;
  return v && fl_value_get_type(v) == FL_VALUE_TYPE_BOOL && fl_value_get_bool(v);
}

const char *vstr(FlValue *map, const char *key) {
  if (!map || fl_value_get_type(map) != FL_VALUE_TYPE_MAP) return "";
  FlValue *v = fl_value_lookup_string(map, key);
  if (!v || fl_value_get_type(v) != FL_VALUE_TYPE_STRING) return "";
  return fl_value_get_string(v);
}

struct TestMessenger {
  GObject parent;
  gpointer data;
  GDestroyNotify destroy;
  FlBinaryMessengerMessageHandler handler;
};
struct TestMessengerClass {
  GObjectClass parent;
};

void messenger_interface(FlBinaryMessengerInterface *iface) {
  iface->set_message_handler_on_channel =
      +[](FlBinaryMessenger *m, const gchar *,
          FlBinaryMessengerMessageHandler handler, gpointer data,
          GDestroyNotify destroy) {
        auto *self = reinterpret_cast<TestMessenger *>(m);
        if (self->destroy) self->destroy(self->data);
        self->data = data;
        self->destroy = destroy;
        self->handler = handler;
      };
  iface->send_response = +[](FlBinaryMessenger *,
                             FlBinaryMessengerResponseHandle *, GBytes *,
                             GError **) -> gboolean { return TRUE; };
  iface->send_on_channel = +[](FlBinaryMessenger *m, const gchar *,
                               GBytes *message, GCancellable *cancel,
                               GAsyncReadyCallback callback, gpointer data) {
    g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
    g_autofree gchar *name = nullptr;
    g_autoptr(FlValue) args = nullptr;
    assert(FL_METHOD_CODEC_GET_CLASS(codec)->decode_method_call(
        FL_METHOD_CODEC(codec), message, &name, &args, nullptr));
    if (g_strcmp0(name, "event") == 0) {
      bool has_x = false, has_y = false;
      const double x = vnum(args, "x", &has_x);
      const double y = vnum(args, "y", &has_y);
      g_events.push_back(RecordedEvent{
          vstr(args, "id"),
          vstr(args, "what"),
          vstr(args, "url"),
          vstr(args, "why"),
          has_x && has_y,
          x,
          y,
          vbool(args, "cancel"),
      });
    }
    auto *task = g_task_new(m, cancel, callback, data);
    static const guint8 success[] = {0, 0};
    g_task_return_pointer(task, g_bytes_new_static(success, sizeof(success)),
                          reinterpret_cast<GDestroyNotify>(g_bytes_unref));
    g_object_unref(task);
  };
  iface->send_on_channel_finish =
      +[](FlBinaryMessenger *, GAsyncResult *result, GError **error) {
        return static_cast<GBytes *>(
            g_task_propagate_pointer(G_TASK(result), error));
      };
}

G_DEFINE_TYPE_WITH_CODE(
    TestMessenger, test_messenger, G_TYPE_OBJECT,
    G_IMPLEMENT_INTERFACE(fl_binary_messenger_get_type(), messenger_interface))
void test_messenger_class_init(TestMessengerClass *) {}
void test_messenger_init(TestMessenger *) {}

struct TestResponse {
  FlBinaryMessengerResponseHandle parent;
};
struct TestResponseClass {
  FlBinaryMessengerResponseHandleClass parent;
};
G_DEFINE_TYPE(TestResponse, test_response,
              fl_binary_messenger_response_handle_get_type())
void test_response_class_init(TestResponseClass *) {}
void test_response_init(TestResponse *) {}

void pump_ms(int ms) {
  const int64_t end = g_get_monotonic_time() + static_cast<int64_t>(ms) * 1000;
  while (g_get_monotonic_time() < end) {
    while (g_main_context_iteration(nullptr, FALSE)) {
    }
    g_usleep(5000);
  }
  while (g_main_context_iteration(nullptr, FALSE)) {
  }
}

bool wait_until(int timeout_ms, const std::function<bool()> &pred) {
  const int64_t end =
      g_get_monotonic_time() + static_cast<int64_t>(timeout_ms) * 1000;
  while (g_get_monotonic_time() < end) {
    while (g_main_context_iteration(nullptr, FALSE)) {
    }
    if (pred()) return true;
    g_usleep(5000);
  }
  while (g_main_context_iteration(nullptr, FALSE)) {
  }
  return pred();
}

void invoke(GObject *messenger, const char *method, FlValue *args) {
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  g_autoptr(GBytes) message =
      FL_METHOD_CODEC_GET_CLASS(codec)->encode_method_call(
          FL_METHOD_CODEC(codec), method, args, nullptr);
  g_autoptr(GObject) response =
      G_OBJECT(g_object_new(test_response_get_type(), nullptr));
  auto *m = reinterpret_cast<TestMessenger *>(messenger);
  assert(m->handler != nullptr);
  m->handler(FL_BINARY_MESSENGER(messenger), "rapp/canvas", message,
             FL_BINARY_MESSENGER_RESPONSE_HANDLE(response), m->data);
  if (args) fl_value_unref(args);
}

int eval_int(WebKitWebView *web, const char *js) {
  struct State {
    bool done = false;
    int value = -1;
  } st;
  webkit_web_view_evaluate_javascript(
      web, js, -1, nullptr, nullptr, nullptr,
      +[](GObject *src, GAsyncResult *res, gpointer data) {
        auto *s = static_cast<State *>(data);
        g_autoptr(GError) err = nullptr;
        g_autoptr(JSCValue) val = webkit_web_view_evaluate_javascript_finish(
            WEBKIT_WEB_VIEW(src), res, &err);
        if (val && jsc_value_is_number(val)) {
          s->value = jsc_value_to_int32(val);
        }
        s->done = true;
      },
      &st);
  assert(wait_until(5000, [&]() { return st.done; }));
  return st.value;
}

void eval_void(WebKitWebView *web, const char *js) {
  bool done = false;
  webkit_web_view_evaluate_javascript(
      web, js, -1, nullptr, nullptr, nullptr,
      +[](GObject *src, GAsyncResult *res, gpointer data) {
        g_autoptr(GError) err = nullptr;
        g_autoptr(JSCValue) val = webkit_web_view_evaluate_javascript_finish(
            WEBKIT_WEB_VIEW(src), res, &err);
        (void)val;
        *static_cast<bool *>(data) = true;
      },
      &done);
  assert(wait_until(5000, [&]() { return done; }));
}

std::string read_file(const char *path) {
  std::ifstream in(path, std::ios::binary);
  assert(in.good());
  std::ostringstream ss;
  ss << in.rdbuf();
  return ss.str();
}

void send_left(WebKitWebView *web, GdkEventType type, double x, double y) {
  GdkEvent *ev = gdk_event_new(type);
  GdkWindow *win = gtk_widget_get_window(GTK_WIDGET(web));
  if (win) ev->button.window = GDK_WINDOW(g_object_ref(win));
  GdkDisplay *display = gtk_widget_get_display(GTK_WIDGET(web));
  GdkSeat *seat = display ? gdk_display_get_default_seat(display) : nullptr;
  GdkDevice *dev = seat ? gdk_seat_get_pointer(seat) : nullptr;
  if (dev) {
    gdk_event_set_device(ev, dev);
    gdk_event_set_source_device(ev, dev);
  }
  ev->button.button = 1;
  ev->button.send_event = TRUE;
  ev->button.x = x;
  ev->button.y = y;
  gtk_widget_event(GTK_WIDGET(web), ev);
  gdk_event_free(ev);
}

void send_left_release(WebKitWebView *web) {
  send_left(web, GDK_BUTTON_RELEASE, 0, 0);
}

int count(const char *what) {
  int n = 0;
  for (const auto &e : g_events) {
    if (e.what == what) ++n;
  }
  return n;
}

const char kHold[] =
    "location.assign('rapp-do:hold?node=rt%2Fk%2Fseat%3Aa&x=10&y=20&width=120&"
    "height=90')";

}  // namespace

int main(int argc, char **argv) {
  gtk_init(&argc, &argv);
  const char *real_lib = g_getenv("RAPP_CANVAS_LIB");
  assert(real_lib && *real_lib);
  const std::string saved_lib(real_lib);
  const char *scene_path = g_getenv("RAPP_CANVAS_SCENE");
  assert(scene_path && *scene_path);

  GtkWindow *main = GTK_WINDOW(gtk_window_new(GTK_WINDOW_TOPLEVEL));
  gtk_window_set_default_size(main, 1000, 700);
  GtkWidget *overlay = gtk_overlay_new();
  GtkWidget *base = gtk_drawing_area_new();
  gtk_widget_set_size_request(base, 1000, 700);
  gtk_container_add(GTK_CONTAINER(overlay), base);
  gtk_container_add(GTK_CONTAINER(main), overlay);
  gtk_widget_show_all(GTK_WIDGET(main));
  pump_ms(100);

  g_autoptr(GObject) messenger =
      G_OBJECT(g_object_new(test_messenger_get_type(), nullptr));

  // 1. missing library says runtime
  g_setenv("RAPP_CANVAS_LIB", "/nonexistent/librapp_canvas.so", TRUE);
  rapp_canvas_register(FL_BINARY_MESSENGER(messenger), GTK_OVERLAY(overlay),
                       main);
  {
    auto *args = fl_value_new_map();
    fl_value_set_string_take(args, "id", fl_value_new_string("c1"));
    invoke(messenger, "create", args);
  }
  assert(g_events.size() == 1);
  assert(g_events[0].id == "c1");
  assert(g_events[0].what == "failed");
  assert(g_events[0].why == "runtime");
  g_events.clear();
  std::puts("PASS missing library says runtime");

  // Load real librapp_canvas.so for remaining tests.
  g_setenv("RAPP_CANVAS_LIB", saved_lib.c_str(), TRUE);
  rapp_canvas_register(FL_BINARY_MESSENGER(messenger), GTK_OVERLAY(overlay),
                       main);
  void *dl = dlopen(saved_lib.c_str(), RTLD_NOLOAD | RTLD_NOW);
  assert(dl != nullptr);
  using ViewForTestFn = WebKitWebView *(*)(const char *);
  auto view_for_test = reinterpret_cast<ViewForTestFn>(
      dlsym(dl, "rapp_canvas_web_view_for_test"));
  assert(view_for_test != nullptr);

  // 2. page loads and takes a set
  {
    auto *args = fl_value_new_map();
    fl_value_set_string_take(args, "id", fl_value_new_string("c1"));
    invoke(messenger, "create", args);
  }
  assert(wait_until(10000, [&]() {
    for (const auto &e : g_events) {
      if (e.id == "c1" && e.what == "ready") return true;
    }
    return false;
  }));
  WebKitWebView *web = view_for_test("c1");
  assert(web != nullptr);

  const std::string scene = read_file(scene_path);
  {
    auto *args = fl_value_new_map();
    fl_value_set_string_take(args, "id", fl_value_new_string("c1"));
    fl_value_set_string_take(args, "scene", fl_value_new_string(scene.c_str()));
    fl_value_set_string_take(args, "opts", fl_value_new_string("{}"));
    invoke(messenger, "set", args);
  }
  int node_count = 0;
  assert(wait_until(5000, [&]() {
    node_count = eval_int(web, "document.querySelectorAll('[data-node]').length");
    return node_count > 0;
  }));
  std::puts("PASS page loads and takes a set");

  // 3. frame places and hides the view
  auto send_frame = [&](int x, int y, int w, int h, bool shown) {
    auto *args = fl_value_new_map();
    fl_value_set_string_take(args, "id", fl_value_new_string("c1"));
    fl_value_set_string_take(args, "x", fl_value_new_int(x));
    fl_value_set_string_take(args, "y", fl_value_new_int(y));
    fl_value_set_string_take(args, "width", fl_value_new_int(w));
    fl_value_set_string_take(args, "height", fl_value_new_int(h));
    fl_value_set_string_take(args, "shown", fl_value_new_bool(shown));
    fl_value_set_string_take(args, "bg", fl_value_new_string("#11161c"));
    invoke(messenger, "frame", args);
  };
  send_frame(40, 60, 400, 300, true);
  assert(wait_until(3000, [&]() {
    if (!gtk_widget_get_visible(GTK_WIDGET(web))) return false;
    GtkAllocation alloc{};
    gtk_widget_get_allocation(GTK_WIDGET(web), &alloc);
    gint rx = -1, ry = -1;
    if (!gtk_widget_translate_coordinates(GTK_WIDGET(web), overlay, 0, 0, &rx,
                                          &ry)) {
      return false;
    }
    return rx == 40 && ry == 60 && alloc.width == 400 && alloc.height == 300;
  }));
  // Minimizing main hides the view immediately until restore.
  {
    GdkEventWindowState st{};
    st.type = GDK_WINDOW_STATE;
    st.changed_mask = GDK_WINDOW_STATE_ICONIFIED;
    st.new_window_state = GDK_WINDOW_STATE_ICONIFIED;
    gboolean handled = FALSE;
    g_signal_emit_by_name(main, "window-state-event", &st, &handled);
    assert(!gtk_widget_get_visible(GTK_WIDGET(web)));
    st.new_window_state = static_cast<GdkWindowState>(0);
    g_signal_emit_by_name(main, "window-state-event", &st, &handled);
    assert(wait_until(1000, [&]() {
      return gtk_widget_get_visible(GTK_WIDGET(web)) == TRUE;
    }));
  }
  send_frame(40, 60, 400, 300, false);
  pump_ms(50);
  assert(!gtk_widget_get_visible(GTK_WIDGET(web)));
  send_frame(40, 60, 400, 300, true);
  pump_ms(50);
  assert(gtk_widget_get_visible(GTK_WIDGET(web)));
  std::puts("PASS frame places and hides the view");

  // 4. no tap, no do
  g_events.clear();
  eval_void(web, "location.assign('rapp-do:open?node=a')");
  pump_ms(500);
  for (const auto &e : g_events) {
    assert(e.what != "do");
  }
  std::puts("PASS no tap, no do");

  // 5. a click then do
  g_events.clear();
  send_left_release(web);
  eval_void(web, "location.assign('rapp-do:open?node=c2%2Fk%2Fitem%3A1')");
  assert(wait_until(3000, [&]() {
    for (const auto &e : g_events) {
      if (e.id == "c1" && e.what == "do" &&
          e.url == "rapp-do:open?node=c2%2Fk%2Fitem%3A1") {
        return true;
      }
    }
    return false;
  }));
  g_events.clear();
  pump_ms(1200);
  eval_void(web, "location.assign('rapp-do:open?node=c2%2Fk%2Fitem%3A1')");
  pump_ms(300);
  for (const auto &e : g_events) {
    assert(e.what != "do");
  }
  std::puts("PASS a click then do");

  // 6. look-alikes are dropped
  g_events.clear();
  for (const char *bad :
       {"rapp-do:run?x", "https://example.com",
        "rapp-app://canvas/index.html?x=1"}) {
    send_left_release(web);
    std::string js = std::string("location.assign('") + bad + "')";
    eval_void(web, js.c_str());
    pump_ms(200);
  }
  for (const auto &e : g_events) {
    assert(e.what != "do");
  }
  assert(g_strcmp0(webkit_web_view_get_uri(web), rapp::canvas::kPage) == 0);
  std::puts("PASS look-alikes are dropped");

  // 6b. hold only while a press is going on (round-table spec §13)
  g_events.clear();
  pump_ms(1200);
  eval_void(web, kHold);
  pump_ms(300);
  assert(count("do") == 0);
  send_left_release(web);
  eval_void(web, kHold);
  pump_ms(300);
  assert(count("do") == 0);
  std::puts("PASS hold_without_a_recent_touch_is_ignored");

  // 6c. a press, then hold: taken once; its release says up where it was let go
  g_events.clear();
  send_left(web, GDK_BUTTON_PRESS, 20, 30);
  for (const char *bad : {"location.assign('rapp-do:holdx?node=a')",
                          "location.assign('rapp-do:Hold?node=a')"}) {
    eval_void(web, bad);
  }
  pump_ms(200);
  assert(count("do") == 0);
  eval_void(web, kHold);
  assert(wait_until(3000, [&]() { return count("do") == 1; }));
  eval_void(web, kHold);
  pump_ms(300);
  assert(count("do") == 1);  // one hold a press
  assert(count("up") == 0);
  send_left(web, GDK_BUTTON_RELEASE, 30, 40);
  assert(wait_until(1000, [&]() { return count("up") == 1; }));
  {
    double ex = 30, ey = 40;
    if (!gtk_widget_get_has_window(GTK_WIDGET(web))) {
      GtkAllocation a{};
      gtk_widget_get_allocation(GTK_WIDGET(web), &a);
      ex -= a.x;
      ey -= a.y;
    }
    for (const auto &e : g_events) {
      if (e.what != "up") continue;
      assert(e.id == "c1" && !e.cancel && e.has_xy);
      assert(e.x > ex - 0.5 && e.x < ex + 0.5 && e.y > ey - 0.5 && e.y < ey + 0.5);
    }
  }
  send_left_release(web);
  pump_ms(100);
  assert(count("up") == 1);  // told once
  std::puts("PASS a hold while pressed says up on release");

  // 6d. a press with no hold says nothing; a broken grab cancels a hold
  g_events.clear();
  send_left(web, GDK_BUTTON_PRESS, 5, 5);
  send_left_release(web);
  pump_ms(100);
  assert(count("up") == 0);
  send_left(web, GDK_BUTTON_PRESS, 5, 5);
  eval_void(web, kHold);
  assert(wait_until(3000, [&]() { return count("do") == 1; }));
  {
    GdkEvent *gb = gdk_event_new(GDK_GRAB_BROKEN);
    gboolean handled = FALSE;
    g_signal_emit_by_name(web, "grab-broken-event", gb, &handled);
    gdk_event_free(gb);
  }
  assert(wait_until(1000, [&]() { return count("up") == 1; }));
  for (const auto &e : g_events) {
    if (e.what == "up") assert(e.cancel && !e.has_xy);
  }
  send_left_release(web);
  pump_ms(100);
  assert(count("up") == 1);
  std::puts("PASS a press without a hold says nothing; a broken grab cancels");

  // 7. detach and attach keep the page
  g_events.clear();
  {
    auto *args = fl_value_new_map();
    fl_value_set_string_take(args, "id", fl_value_new_string("c1"));
    fl_value_set_string_take(args, "title",
                             fl_value_new_string("rapp · 进度"));
    invoke(messenger, "detach", args);
  }
  assert(wait_until(3000, [&]() {
    for (const auto &e : g_events) {
      if (e.id == "c1" && e.what == "detached") return true;
    }
    return false;
  }));
  GtkWidget *top = gtk_widget_get_toplevel(GTK_WIDGET(web));
  assert(top != GTK_WIDGET(main));
  assert(GTK_IS_WINDOW(top));
  assert(g_strcmp0(gtk_window_get_title(GTK_WINDOW(top)), "rapp · 进度") == 0);
  assert(eval_int(web, "document.querySelectorAll('[data-node]').length") ==
         node_count);
  GtkWidget *parent_while_detached = gtk_widget_get_parent(GTK_WIDGET(web));
  send_frame(0, 0, 100, 100, false);
  pump_ms(50);
  assert(gtk_widget_get_parent(GTK_WIDGET(web)) == parent_while_detached);

  g_events.clear();
  {
    auto *args = fl_value_new_map();
    fl_value_set_string_take(args, "id", fl_value_new_string("c1"));
    invoke(messenger, "attach", args);
  }
  assert(wait_until(3000, [&]() {
    for (const auto &e : g_events) {
      if (e.id == "c1" && e.what == "attached") return true;
    }
    return false;
  }));
  assert(gtk_widget_get_toplevel(GTK_WIDGET(web)) == GTK_WIDGET(main));
  assert(eval_int(web, "document.querySelectorAll('[data-node]').length") ==
         node_count);
  std::puts("PASS detach and attach keep the page");

  // 8. the close button asks the app
  g_events.clear();
  {
    auto *args = fl_value_new_map();
    fl_value_set_string_take(args, "id", fl_value_new_string("c1"));
    fl_value_set_string_take(args, "title",
                             fl_value_new_string("rapp · 进度"));
    invoke(messenger, "detach", args);
  }
  pump_ms(100);
  GtkWidget *detached_win = gtk_widget_get_toplevel(GTK_WIDGET(web));
  assert(detached_win != GTK_WIDGET(main));
  bool destroyed = false;
  g_signal_connect(
      detached_win, "destroy",
      G_CALLBACK(+[](GtkWidget *, gpointer p) {
        *static_cast<bool *>(p) = true;
      }),
      &destroyed);
  GdkEventAny del{};
  del.type = GDK_DELETE;
  gboolean del_ret = FALSE;
  g_signal_emit_by_name(detached_win, "delete-event", &del, &del_ret);
  assert(del_ret == TRUE);
  assert(!destroyed);
  assert(wait_until(1000, [&]() {
    for (const auto &e : g_events) {
      if (e.id == "c1" && e.what == "closed") return true;
    }
    return false;
  }));
  {
    auto *args = fl_value_new_map();
    fl_value_set_string_take(args, "id", fl_value_new_string("c1"));
    invoke(messenger, "close", args);
  }
  pump_ms(50);
  assert(destroyed);
  assert(view_for_test("c1") == nullptr);
  // Stray frame for closed id is ignored cleanly.
  send_frame(0, 0, 100, 100, false);
  std::puts("PASS the close button asks the app");

  gtk_widget_destroy(GTK_WIDGET(main));
  dlclose(dl);
  std::puts("PASS linux canvas web shell");
  return 0;
}
