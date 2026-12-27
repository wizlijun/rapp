// Linux WebKitGTK shell for the project canvas (canvas plan D, Tasks 8-9;
// spec §10, U18, D34, DD1-DD5, DD8, DD10-DD11). Built as lib/librapp_canvas.so
// and loaded via dlopen so rApp starts cleanly even without webkit2gtk-4.1.
#include "rapp_canvas_web.h"
#include "canvas_rules.h"

#include <algorithm>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace {

struct CanvasWebShell;

struct Page {
  std::string id;
  CanvasWebShell *shell = nullptr;
  WebKitWebView *web = nullptr;
  GtkWindow *detached = nullptr;
  bool ready = false;
  bool has_frame = false;
  GdkRectangle frame = {0, 0, 0, 0};
  bool shown = false;
  std::string bg;
  rapp::canvas::Taps taps;
  bool reloaded = false;
  int64_t ready_at_ms = 0;
  gulong delete_handler = 0;
};

struct CanvasWebShell {
  FlMethodChannel *channel = nullptr;
  GtkOverlay *overlay = nullptr;
  GtkWindow *main = nullptr;
  std::filesystem::path root;
  std::map<std::string, std::unique_ptr<Page>> pages;
  bool main_hidden = false;
  guint restore_timer = 0;
};

CanvasWebShell *g_active_shell = nullptr;

int64_t now_ms() { return g_get_monotonic_time() / 1000; }

std::filesystem::path resolve_root() {
  if (const char *env = g_getenv("RAPP_CANVAS_ROOT"); env && *env) {
    return std::filesystem::path(env);
  }
  std::error_code ec;
  auto exe = std::filesystem::read_symlink("/proc/self/exe", ec);
  if (ec || exe.empty()) {
    return std::filesystem::path("data/flutter_assets/assets/pages/canvas");
  }
  return exe.parent_path() / "data" / "flutter_assets" / "assets" / "pages" /
         "canvas";
}

FlValue *map_lookup(FlValue *map, const char *key) {
  if (!map || fl_value_get_type(map) != FL_VALUE_TYPE_MAP) return nullptr;
  return fl_value_lookup_string(map, key);
}

const char *arg_str(FlValue *map, const char *key) {
  FlValue *v = map_lookup(map, key);
  if (!v || fl_value_get_type(v) != FL_VALUE_TYPE_STRING) return nullptr;
  return fl_value_get_string(v);
}

bool arg_int(FlValue *map, const char *key, int &out) {
  FlValue *v = map_lookup(map, key);
  if (!v) return false;
  if (fl_value_get_type(v) == FL_VALUE_TYPE_INT) {
    out = static_cast<int>(fl_value_get_int(v));
    return true;
  }
  if (fl_value_get_type(v) == FL_VALUE_TYPE_FLOAT) {
    out = static_cast<int>(fl_value_get_float(v));
    return true;
  }
  return false;
}

bool arg_bool(FlValue *map, const char *key, bool &out) {
  FlValue *v = map_lookup(map, key);
  if (!v || fl_value_get_type(v) != FL_VALUE_TYPE_BOOL) return false;
  out = fl_value_get_bool(v);
  return true;
}

void tell(CanvasWebShell *shell, const std::string &id, const char *what,
          const char *url = nullptr, const char *why = nullptr) {
  if (!shell || !shell->channel) return;
  g_autoptr(FlValue) ev = fl_value_new_map();
  fl_value_set_string_take(ev, "id", fl_value_new_string(id.c_str()));
  fl_value_set_string_take(ev, "what", fl_value_new_string(what));
  if (url) fl_value_set_string_take(ev, "url", fl_value_new_string(url));
  if (why) fl_value_set_string_take(ev, "why", fl_value_new_string(why));
  fl_method_channel_invoke_method(shell->channel, "event", ev, nullptr, nullptr,
                                  nullptr);
}

void on_uri_scheme(WebKitURISchemeRequest *request, gpointer user_data) {
  const auto *root = static_cast<const std::filesystem::path *>(user_data);
  const char *uri = webkit_uri_scheme_request_get_uri(request);
  auto path = rapp::canvas::file(uri ? uri : "", *root);
  if (!path) {
    GError *err = g_error_new_literal(G_IO_ERROR, G_IO_ERROR_NOT_FOUND,
                                      "Canvas asset not found");
    webkit_uri_scheme_request_finish_error(request, err);
    g_error_free(err);
    return;
  }
  std::ifstream in(*path, std::ios::binary | std::ios::ate);
  if (!in) {
    GError *err = g_error_new_literal(G_IO_ERROR, G_IO_ERROR_NOT_FOUND,
                                      "Canvas asset unreadable");
    webkit_uri_scheme_request_finish_error(request, err);
    g_error_free(err);
    return;
  }
  const auto size = in.tellg();
  std::vector<char> buf(size > 0 ? static_cast<size_t>(size) : 0);
  in.seekg(0, std::ios::beg);
  if (!buf.empty() && !in.read(buf.data(), static_cast<std::streamsize>(buf.size()))) {
    GError *err = g_error_new_literal(G_IO_ERROR, G_IO_ERROR_FAILED,
                                      "Canvas asset read failed");
    webkit_uri_scheme_request_finish_error(request, err);
    g_error_free(err);
    return;
  }
  GBytes *bytes = g_bytes_new(buf.data(), buf.size());
  GInputStream *stream = g_memory_input_stream_new_from_bytes(bytes);
  webkit_uri_scheme_request_finish(request, stream,
                                   static_cast<gint64>(buf.size()),
                                   rapp::canvas::mime(*path));
  g_object_unref(stream);
  g_bytes_unref(bytes);
}

gboolean on_context_menu(WebKitWebView *, WebKitContextMenu *, GdkEvent *,
                         WebKitHitTestResult *, gpointer) {
  return TRUE;
}

void on_load_changed(WebKitWebView *web, WebKitLoadEvent load_event,
                     gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  if (load_event == WEBKIT_LOAD_COMMITTED) {
    page->ready = false;
    return;
  }
  if (load_event != WEBKIT_LOAD_FINISHED) return;
  const char *uri = webkit_web_view_get_uri(web);
  if (uri && rapp::canvas::is_page(uri)) {
    page->ready = true;
    page->ready_at_ms = now_ms();
    tell(page->shell, page->id, "ready");
  }
}

gboolean on_load_failed(WebKitWebView *, WebKitLoadEvent, gchar *failing_uri,
                        GError *error, gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  if (error && error->domain == WEBKIT_POLICY_ERROR) return TRUE;
  if (!page->ready && failing_uri && rapp::canvas::is_page(failing_uri)) {
    tell(page->shell, page->id, "failed");
    return TRUE;
  }
  return FALSE;
}

// The end of a press a hold was taken from (round-table spec §13): where it was
// let go, in logical pixels from the web view's top left, or cancelled.
void tell_up(Page *page, bool cancelled, bool has_xy = false, double x = 0,
             double y = 0) {
  if (!page->shell || !page->shell->channel) return;
  g_autoptr(FlValue) ev = fl_value_new_map();
  fl_value_set_string_take(ev, "id", fl_value_new_string(page->id.c_str()));
  fl_value_set_string_take(ev, "what", fl_value_new_string("up"));
  if (cancelled) {
    fl_value_set_string_take(ev, "cancel", fl_value_new_bool(TRUE));
  } else if (has_xy) {
    fl_value_set_string_take(ev, "x", fl_value_new_float(x));
    fl_value_set_string_take(ev, "y", fl_value_new_float(y));
  }
  fl_method_channel_invoke_method(page->shell->channel, "event", ev, nullptr,
                                  nullptr, nullptr);
}

// A press a hold was taken from will not be seen to its end (the view moves or
// hides, a grab broke, the web process died): Dart is told it was cancelled.
void cancel_hold(Page *page) {
  if (page && page->taps.cancel()) tell_up(page, true);
}

// ([x], [y]) on [window] in [widget]'s own coordinates (GTK's logical pixels
// from its top left); false when [window] is not the widget's or below it.
bool widget_point(GtkWidget *widget, GdkWindow *window, double x, double y,
                  double *out_x, double *out_y) {
  GdkWindow *own = gtk_widget_get_window(widget);
  if (!own || !window) return false;
  while (window && window != own) {
    gdouble px = x, py = y;
    gdk_window_coords_to_parent(window, x, y, &px, &py);
    x = px;
    y = py;
    window = gdk_window_get_parent(window);
  }
  if (!window) return false;
  if (!gtk_widget_get_has_window(widget)) {
    GtkAllocation a{};
    gtk_widget_get_allocation(widget, &a);
    x -= a.x;
    y -= a.y;
  }
  *out_x = x;
  *out_y = y;
  return true;
}

// The press ended at ([x], [y]) on [window]: a hold taken from it is told.
void press_ended(Page *page, GtkWidget *widget, GdkWindow *window, double x,
                 double y) {
  if (!page->taps.up(now_ms())) return;
  double wx = 0, wy = 0;
  const bool has_xy = widget_point(widget, window, x, y, &wx, &wy);
  tell_up(page, false, has_xy, wx, wy);
}

// Only real input counts (never a script's): the left button or a touch. With
// Orca the page gets no press from a screen reader's activation (that is a
// click or a key), so no hold comes from it; a tap (open) does everything a
// hold does on the round table (round-table spec §19 #10).
gboolean on_button_press(GtkWidget *, GdkEventButton *event,
                         gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  // Not the second press of a double click (GDK_2BUTTON_PRESS): its first
  // GDK_BUTTON_PRESS came before it.
  if (event && event->button == 1 && event->type == GDK_BUTTON_PRESS) {
    page->taps.down(now_ms());
  }
  return FALSE;
}

gboolean on_button_release(GtkWidget *widget, GdkEventButton *event,
                           gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  if (event && event->button == 1) {
    press_ended(page, widget, event->window, event->x, event->y);
  }
  return FALSE;
}

gboolean on_touch_event(GtkWidget *widget, GdkEventTouch *event,
                        gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  if (!event) return FALSE;
  switch (event->type) {
    case GDK_TOUCH_BEGIN:
      // A second finger is a pinch, not a hold.
      if (page->taps.pressed()) {
        cancel_hold(page);
      } else {
        page->taps.down(now_ms());
      }
      break;
    case GDK_TOUCH_END:
      press_ended(page, widget, event->window, event->x, event->y);
      break;
    case GDK_TOUCH_CANCEL:
      cancel_hold(page);
      break;
    default:
      break;
  }
  return FALSE;
}

gboolean on_grab_broken(GtkWidget *, GdkEvent *, gpointer user_data) {
  cancel_hold(static_cast<Page *>(user_data));
  return FALSE;
}

gboolean on_key_press(GtkWidget *, GdkEventKey *event, gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  if (event && (event->keyval == GDK_KEY_Return ||
                event->keyval == GDK_KEY_KP_Enter ||
                event->keyval == GDK_KEY_space)) {
    page->taps.key(now_ms());
  }
  return FALSE;
}

gboolean on_decide_policy(WebKitWebView *, WebKitPolicyDecision *decision,
                          WebKitPolicyDecisionType type, gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  if (type == WEBKIT_POLICY_DECISION_TYPE_NEW_WINDOW_ACTION) {
    webkit_policy_decision_ignore(decision);
    return TRUE;
  }
  if (type != WEBKIT_POLICY_DECISION_TYPE_NAVIGATION_ACTION) {
    return FALSE;
  }
  auto *nav = WEBKIT_NAVIGATION_POLICY_DECISION(decision);
  WebKitNavigationAction *action =
      webkit_navigation_policy_decision_get_navigation_action(nav);
  WebKitURIRequest *req =
      action ? webkit_navigation_action_get_request(action) : nullptr;
  const char *uri = req ? webkit_uri_request_get_uri(req) : nullptr;
  const char *frame_name =
      action ? webkit_navigation_action_get_frame_name(action) : nullptr;
  const bool main_frame = (frame_name == nullptr || frame_name[0] == '\0');
  // Rely on native GTK input events only (same as macOS CanvasWeb.swift):
  // WebKitGTK marks evaluate_javascript() calls with is_user_gesture=TRUE.
  const int64_t now = now_ms();
  const bool tapped = page->taps.just_now(now);
  const bool holding = page->taps.holding(now);

  switch (rapp::canvas::decide(uri ? uri : "", main_frame, tapped, holding)) {
    case rapp::canvas::Nav::allow:
      webkit_policy_decision_use(decision);
      return TRUE;
    case rapp::canvas::Nav::act:
      webkit_policy_decision_ignore(decision);
      if (rapp::canvas::action(uri ? uri : "") == "hold") page->taps.took_hold();
      tell(page->shell, page->id, "do", uri);
      return TRUE;
    case rapp::canvas::Nav::cancel:
      webkit_policy_decision_ignore(decision);
      return TRUE;
  }
  webkit_policy_decision_ignore(decision);
  return TRUE;
}

void on_web_process_terminated(WebKitWebView *web,
                               WebKitWebProcessTerminationReason,
                               gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  cancel_hold(page);
  const int64_t now = now_ms();
  // One automatic reload per crash; budget refills after 30 s alive.
  if (page->reloaded && (page->ready_at_ms == 0 || now - page->ready_at_ms < 30000)) {
    page->ready = false;
    tell(page->shell, page->id, "failed");
    return;
  }
  page->reloaded = true;
  page->ready = false;
  webkit_web_view_reload(web);
}

gboolean on_detached_delete(GtkWidget *, GdkEvent *, gpointer user_data) {
  auto *page = static_cast<Page *>(user_data);
  tell(page->shell, page->id, "closed");
  return TRUE;
}

gboolean on_get_child_position(GtkOverlay *, GtkWidget *widget,
                               GdkRectangle *allocation, gpointer user_data) {
  auto *shell = static_cast<CanvasWebShell *>(user_data);
  for (const auto &kv : shell->pages) {
    Page *p = kv.second.get();
    if (!p->detached && GTK_WIDGET(p->web) == widget && p->has_frame) {
      *allocation = p->frame;
      return TRUE;
    }
  }
  return FALSE;
}

void hide_embedded_views(CanvasWebShell *shell) {
  for (const auto &kv : shell->pages) {
    Page *p = kv.second.get();
    if (!p->detached && p->web) {
      gtk_widget_hide(GTK_WIDGET(p->web));
    }
  }
}

gboolean on_restore_check(gpointer user_data) {
  auto *shell = static_cast<CanvasWebShell *>(user_data);
  shell->restore_timer = 0;
  if (shell->main_hidden) return G_SOURCE_REMOVE;
  for (const auto &kv : shell->pages) {
    Page *p = kv.second.get();
    if (!p->detached && p->web && p->shown && p->has_frame &&
        p->frame.width >= 1 && p->frame.height >= 1) {
      gtk_widget_show(GTK_WIDGET(p->web));
      gtk_widget_queue_resize(GTK_WIDGET(shell->overlay));
    }
  }
  return G_SOURCE_REMOVE;
}

void schedule_restore(CanvasWebShell *shell) {
  if (shell->restore_timer) {
    g_source_remove(shell->restore_timer);
    shell->restore_timer = 0;
  }
  // Wait briefly after restore so Flutter paints its first frame and LockGate
  // can send `frame {shown: false}` if the app locked while minimized.
  shell->restore_timer = g_timeout_add(50, on_restore_check, shell);
}

gboolean on_main_window_state(GtkWidget *, GdkEventWindowState *event,
                              gpointer user_data) {
  auto *shell = static_cast<CanvasWebShell *>(user_data);
  if (!event || !(event->changed_mask & GDK_WINDOW_STATE_ICONIFIED)) {
    return FALSE;
  }
  const bool iconified = (event->new_window_state & GDK_WINDOW_STATE_ICONIFIED) != 0;
  if (iconified) {
    shell->main_hidden = true;
    if (shell->restore_timer) {
      g_source_remove(shell->restore_timer);
      shell->restore_timer = 0;
    }
    hide_embedded_views(shell);
  } else {
    shell->main_hidden = false;
    schedule_restore(shell);
  }
  return FALSE;
}

void on_main_hide(GtkWidget *, gpointer user_data) {
  auto *shell = static_cast<CanvasWebShell *>(user_data);
  shell->main_hidden = true;
  if (shell->restore_timer) {
    g_source_remove(shell->restore_timer);
    shell->restore_timer = 0;
  }
  hide_embedded_views(shell);
}

void on_main_show(GtkWidget *, gpointer user_data) {
  auto *shell = static_cast<CanvasWebShell *>(user_data);
  if (shell->main_hidden) {
    shell->main_hidden = false;
    schedule_restore(shell);
  }
}

void destroy_page(CanvasWebShell *shell, Page *page) {
  if (!page || !page->web) return;
  webkit_web_view_stop_loading(page->web);
  g_signal_handlers_disconnect_by_data(page->web, page);
  if (page->detached) {
    if (page->delete_handler) {
      g_signal_handler_disconnect(page->detached, page->delete_handler);
      page->delete_handler = 0;
    }
    GtkWindow *win = page->detached;
    page->detached = nullptr;
    gtk_widget_destroy(GTK_WIDGET(win));
    page->web = nullptr;
    return;
  }
  GtkWidget *parent = gtk_widget_get_parent(GTK_WIDGET(page->web));
  if (parent && GTK_IS_CONTAINER(parent)) {
    gtk_container_remove(GTK_CONTAINER(parent), GTK_WIDGET(page->web));
  } else {
    gtk_widget_destroy(GTK_WIDGET(page->web));
  }
  page->web = nullptr;
  (void)shell;
}

void handle_create(CanvasWebShell *shell, const std::string &id) {
  if (id.empty() || shell->pages.count(id)) return;

  auto page = std::make_unique<Page>();
  page->id = id;
  page->shell = shell;

  WebKitWebContext *ctx = webkit_web_context_new_ephemeral();
  auto *root_copy = new std::filesystem::path(shell->root);
  webkit_web_context_register_uri_scheme(
      ctx, "rapp-app", on_uri_scheme, root_copy,
      +[](gpointer p) { delete static_cast<std::filesystem::path *>(p); });
  webkit_security_manager_register_uri_scheme_as_secure(
      webkit_web_context_get_security_manager(ctx), "rapp-app");

  WebKitSettings *settings = webkit_settings_new();
  webkit_settings_set_enable_developer_extras(settings, FALSE);
  webkit_settings_set_enable_html5_local_storage(settings, FALSE);
  webkit_settings_set_enable_html5_database(settings, FALSE);
  webkit_settings_set_javascript_can_open_windows_automatically(settings, FALSE);
  webkit_settings_set_enable_back_forward_navigation_gestures(settings, FALSE);
  webkit_settings_set_allow_file_access_from_file_urls(settings, FALSE);
  webkit_settings_set_allow_universal_access_from_file_urls(settings, FALSE);
  // Media plays as the page asks: on its own and in the page (WebKitGTK's
  // defaults too; said here so that they stay).
  webkit_settings_set_media_playback_requires_user_gesture(settings, FALSE);
  webkit_settings_set_media_playback_allows_inline(settings, TRUE);

  WebKitWebView *web = WEBKIT_WEB_VIEW(g_object_new(
      WEBKIT_TYPE_WEB_VIEW, "web-context", ctx, "settings", settings, nullptr));
  g_object_unref(settings);
  g_object_unref(ctx);

  page->web = web;
  Page *raw = page.get();
  shell->pages.emplace(id, std::move(page));

  gtk_widget_add_events(GTK_WIDGET(web),
                        GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK |
                            GDK_TOUCH_MASK | GDK_KEY_PRESS_MASK);
  g_signal_connect(web, "context-menu", G_CALLBACK(on_context_menu), raw);
  g_signal_connect(web, "load-changed", G_CALLBACK(on_load_changed), raw);
  g_signal_connect(web, "load-failed", G_CALLBACK(on_load_failed), raw);
  g_signal_connect(web, "decide-policy", G_CALLBACK(on_decide_policy), raw);
  g_signal_connect(web, "button-press-event", G_CALLBACK(on_button_press),
                   raw);
  g_signal_connect(web, "button-release-event", G_CALLBACK(on_button_release),
                   raw);
  g_signal_connect(web, "grab-broken-event", G_CALLBACK(on_grab_broken), raw);
  g_signal_connect(web, "touch-event", G_CALLBACK(on_touch_event), raw);
  g_signal_connect(web, "key-press-event", G_CALLBACK(on_key_press), raw);
  g_signal_connect(web, "web-process-terminated",
                   G_CALLBACK(on_web_process_terminated), raw);

  gtk_overlay_add_overlay(shell->overlay, GTK_WIDGET(web));
  gtk_widget_hide(GTK_WIDGET(web));
  webkit_web_view_load_uri(web, rapp::canvas::kPage);
}

void handle_frame(CanvasWebShell *shell, Page *page, FlValue *args) {
  if (!page || page->detached) return;
  int x = 0, y = 0, w = 0, h = 0;
  bool shown = false;
  if (!arg_int(args, "x", x) || !arg_int(args, "y", y) ||
      !arg_int(args, "width", w) || !arg_int(args, "height", h) ||
      !arg_bool(args, "shown", shown)) {
    return;
  }
  page->frame = {x, y, std::max(0, w), std::max(0, h)};
  page->has_frame = true;
  page->shown = shown;

  if (const char *bg = arg_str(args, "bg"); bg && *bg && page->bg != bg) {
    GdkRGBA rgba{};
    if (gdk_rgba_parse(&rgba, bg)) {
      webkit_web_view_set_background_color(page->web, &rgba);
      page->bg = bg;
    }
  }

  if (page->shown && !shell->main_hidden && page->frame.width >= 1 &&
      page->frame.height >= 1) {
    gtk_widget_show(GTK_WIDGET(page->web));
    gtk_widget_queue_allocate(GTK_WIDGET(shell->overlay));
    gtk_widget_queue_resize(GTK_WIDGET(shell->overlay));
  } else {
    cancel_hold(page);
    gtk_widget_hide(GTK_WIDGET(page->web));
  }
}

void handle_script(Page *page, const char *method, FlValue *args) {
  if (!page || !page->ready) return;
  std::map<std::string, std::string> kv;
  for (const char *k : {"scene", "opts", "patch", "theme", "node"}) {
    if (const char *v = arg_str(args, k)) {
      kv.emplace(k, v);
    }
  }
  const std::string js = rapp::canvas::script(method, kv);
  if (js.empty()) return;
  webkit_web_view_evaluate_javascript(
      page->web, js.c_str(), static_cast<gssize>(js.size()), nullptr, nullptr,
      nullptr, nullptr, nullptr);
}

void place_detached_window(GtkWindow *win, GtkWindow *main, int w, int h) {
  int mx = 0, my = 0, mw = 0, mh = 0;
  gtk_window_get_position(main, &mx, &my);
  gtk_window_get_size(main, &mw, &mh);

  GdkRectangle work = {0, 0, 1920, 1080};
  bool have_work = false;
  if (GdkDisplay *display = gtk_widget_get_display(GTK_WIDGET(main))) {
    GdkMonitor *monitor = nullptr;
    if (GdkWindow *gw = gtk_widget_get_window(GTK_WIDGET(main))) {
      monitor = gdk_display_get_monitor_at_window(display, gw);
    }
    if (!monitor) monitor = gdk_display_get_primary_monitor(display);
    if (!monitor && gdk_display_get_n_monitors(display) > 0) {
      monitor = gdk_display_get_monitor(display, 0);
    }
    if (monitor) {
      gdk_monitor_get_workarea(monitor, &work);
      have_work = work.width > 0 && work.height > 0;
    }
  }

  int x = mx + mw;
  int y = my;
  if (have_work) {
    if (x + w > work.x + work.width) {
      x = mx + 40;
      y = my + 40;
    }
    x = std::clamp(x, work.x, std::max(work.x, work.x + work.width - w));
    y = std::clamp(y, work.y, std::max(work.y, work.y + work.height - h));
  }
  gtk_window_move(win, x, y);
}

void handle_detach(CanvasWebShell *shell, Page *page, const char *title) {
  if (!page) return;
  cancel_hold(page);
  const char *caption = (title && *title) ? title : "rApp";
  if (page->detached) {
    gtk_window_set_title(page->detached, caption);
    gtk_window_present(page->detached);
    return;
  }

  GtkAllocation alloc{};
  gtk_widget_get_allocation(GTK_WIDGET(page->web), &alloc);
  int w = alloc.width >= 1 && alloc.height >= 1
              ? alloc.width
              : (page->has_frame && page->frame.width >= 1 ? page->frame.width : 900);
  int h = alloc.width >= 1 && alloc.height >= 1
              ? alloc.height
              : (page->has_frame && page->frame.height >= 1 ? page->frame.height : 640);

  GtkWindow *win = GTK_WINDOW(gtk_window_new(GTK_WINDOW_TOPLEVEL));
  gtk_window_set_title(win, caption);
  gtk_window_set_default_size(win, w, h);
  gtk_widget_set_size_request(GTK_WIDGET(win), 320, 240);
  place_detached_window(win, shell->main, w, h);
  page->delete_handler =
      g_signal_connect(win, "delete-event", G_CALLBACK(on_detached_delete), page);

  g_object_ref(page->web);
  gtk_container_remove(GTK_CONTAINER(shell->overlay), GTK_WIDGET(page->web));
  gtk_container_add(GTK_CONTAINER(win), GTK_WIDGET(page->web));
  page->detached = win;
  gtk_widget_show_all(GTK_WIDGET(win));
  gtk_window_present(win);
  g_object_unref(page->web);

  tell(shell, page->id, "detached");
}

void handle_attach(CanvasWebShell *shell, Page *page) {
  if (!page || !page->detached) return;
  cancel_hold(page);
  GtkWindow *win = page->detached;
  page->detached = nullptr;
  if (page->delete_handler) {
    g_signal_handler_disconnect(win, page->delete_handler);
    page->delete_handler = 0;
  }

  g_object_ref(page->web);
  gtk_container_remove(GTK_CONTAINER(win), GTK_WIDGET(page->web));
  gtk_overlay_add_overlay(shell->overlay, GTK_WIDGET(page->web));
  gtk_widget_hide(GTK_WIDGET(page->web));
  g_object_unref(page->web);

  gtk_widget_destroy(GTK_WIDGET(win));
  gtk_window_present(shell->main);
  tell(shell, page->id, "attached");
}

void on_method_call(FlMethodChannel *, FlMethodCall *call, gpointer user_data) {
  auto *shell = static_cast<CanvasWebShell *>(user_data);
  const char *method = fl_method_call_get_name(call);
  FlValue *args = fl_method_call_get_args(call);
  const char *id_c = arg_str(args, "id");
  const std::string id = id_c ? id_c : "";
  auto find_page = [&]() -> Page * {
    auto it = shell->pages.find(id);
    return it == shell->pages.end() ? nullptr : it->second.get();
  };

  if (g_strcmp0(method, "create") == 0) {
    handle_create(shell, id);
    fl_method_call_respond_success(call, nullptr, nullptr);
  } else if (g_strcmp0(method, "frame") == 0) {
    handle_frame(shell, find_page(), args);
    fl_method_call_respond_success(call, nullptr, nullptr);
  } else if (g_strcmp0(method, "set") == 0 || g_strcmp0(method, "patch") == 0 ||
             g_strcmp0(method, "theme") == 0 || g_strcmp0(method, "fit") == 0 ||
             g_strcmp0(method, "select") == 0) {
    handle_script(find_page(), method, args);
    fl_method_call_respond_success(call, nullptr, nullptr);
  } else if (g_strcmp0(method, "detach") == 0) {
    handle_detach(shell, find_page(), arg_str(args, "title"));
    fl_method_call_respond_success(call, nullptr, nullptr);
  } else if (g_strcmp0(method, "attach") == 0) {
    handle_attach(shell, find_page());
    fl_method_call_respond_success(call, nullptr, nullptr);
  } else if (g_strcmp0(method, "raise") == 0) {
    Page *p = find_page();
    if (p && p->detached) {
      gtk_window_present(p->detached);
    } else if (shell->main) {
      gtk_window_deiconify(shell->main);
      gtk_window_present(shell->main);
    }
    fl_method_call_respond_success(call, nullptr, nullptr);
  } else if (g_strcmp0(method, "showMain") == 0) {
    if (shell->main) {
      gtk_window_deiconify(shell->main);
      gtk_window_present(shell->main);
    }
    fl_method_call_respond_success(call, nullptr, nullptr);
  } else if (g_strcmp0(method, "close") == 0) {
    auto it = shell->pages.find(id);
    if (it != shell->pages.end()) {
      destroy_page(shell, it->second.get());
      shell->pages.erase(it);
    }
    fl_method_call_respond_success(call, nullptr, nullptr);
  } else {
    fl_method_call_respond_not_implemented(call, nullptr);
  }
}

void shell_free(gpointer p) {
  auto *shell = static_cast<CanvasWebShell *>(p);
  if (g_active_shell == shell) g_active_shell = nullptr;
  if (shell->restore_timer) {
    g_source_remove(shell->restore_timer);
    shell->restore_timer = 0;
  }
  if (shell->overlay) {
    g_object_remove_weak_pointer(G_OBJECT(shell->overlay),
                                 reinterpret_cast<gpointer *>(&shell->overlay));
    g_signal_handlers_disconnect_by_data(shell->overlay, shell);
    shell->overlay = nullptr;
  }
  if (shell->main) {
    g_object_remove_weak_pointer(G_OBJECT(shell->main),
                                 reinterpret_cast<gpointer *>(&shell->main));
    g_signal_handlers_disconnect_by_data(shell->main, shell);
    shell->main = nullptr;
  }
  for (auto &kv : shell->pages) {
    destroy_page(shell, kv.second.get());
  }
  shell->pages.clear();
  if (shell->channel) {
    fl_method_channel_set_method_call_handler(shell->channel, nullptr, nullptr,
                                              nullptr);
    g_object_unref(shell->channel);
  }
  delete shell;
}

}  // namespace

extern "C" void rapp_canvas_web_register(FlBinaryMessenger *messenger,
                                         GtkOverlay *overlay, GtkWindow *main) {
  auto *shell = new CanvasWebShell();
  shell->overlay = overlay;
  shell->main = main;
  shell->root = resolve_root();
  g_object_add_weak_pointer(G_OBJECT(overlay),
                            reinterpret_cast<gpointer *>(&shell->overlay));
  g_object_add_weak_pointer(G_OBJECT(main),
                            reinterpret_cast<gpointer *>(&shell->main));

  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  shell->channel = fl_method_channel_new(messenger, "rapp/canvas",
                                         FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(shell->channel, on_method_call,
                                            shell, nullptr);

  g_signal_connect(overlay, "get-child-position",
                   G_CALLBACK(on_get_child_position), shell);
  g_signal_connect(main, "window-state-event", G_CALLBACK(on_main_window_state),
                   shell);
  g_signal_connect(main, "hide", G_CALLBACK(on_main_hide), shell);
  g_signal_connect(main, "show", G_CALLBACK(on_main_show), shell);

  g_active_shell = shell;
  g_object_set_data_full(G_OBJECT(main), "rapp-canvas", shell, shell_free);
}

extern "C" WebKitWebView *rapp_canvas_web_view_for_test(const char *id) {
  if (!g_active_shell || !id) return nullptr;
  auto it = g_active_shell->pages.find(id);
  return it == g_active_shell->pages.end() ? nullptr : it->second->web;
}
