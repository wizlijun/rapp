#include "rapp_windows.h"
#include "rapp_candidates_gtk.h"
#include "rapp_visibility.h"
#include "rapp_words.h"
#include <algorithm>
#include <cmath>
#include <cstring>
#include <deque>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace {
FlValue *get(FlValue *m, const char *k) {
  return m && fl_value_get_type(m) == FL_VALUE_TYPE_MAP
             ? fl_value_lookup_string(m, k)
             : nullptr;
}
const char *text(FlValue *v) {
  return v && fl_value_get_type(v) == FL_VALUE_TYPE_STRING
             ? fl_value_get_string(v)
             : "";
}
int64_t integer(FlValue *v) {
  return v && fl_value_get_type(v) == FL_VALUE_TYPE_INT ? fl_value_get_int(v)
                                                        : 0;
}
double number(FlValue *v) {
  return v && fl_value_get_type(v) == FL_VALUE_TYPE_FLOAT
             ? fl_value_get_float(v)
             : integer(v);
}
void put(FlValue *m, const char *k, FlValue *v) {
  fl_value_set_string_take(m, k, v);
}
void setint(FlValue *m, const char *k, int64_t v) {
  put(m, k, fl_value_new_int(v));
}
void settext(FlValue *m, const char *k, const std::string &v) {
  put(m, k, fl_value_new_string(v.c_str()));
}
// The host sends front-to-back, so a nested popup can precede its parent.
// Create back-to-front with parents first; ignore cyclic parent chains.
std::vector<FlValue *> ordered_windows(FlValue *table) {
  std::vector<FlValue *> pending, ordered;
  if (!table)
    return ordered;
  for (size_t i = fl_value_get_length(table); i > 0; i--)
    pending.push_back(fl_value_get_list_value(table, i - 1));
  while (!pending.empty()) {
    auto next =
        std::find_if(pending.begin(), pending.end(), [&](FlValue *window) {
          auto parent = integer(get(window, "parent"));
          return std::none_of(pending.begin(), pending.end(),
                              [parent](FlValue *other) {
                                return integer(get(other, "id")) == parent;
                              });
        });
    if (next == pending.end())
      break;
    ordered.push_back(*next);
    pending.erase(next);
  }
  return ordered;
}
struct Session;
void schedule_composer(Session *s);
bool composing(Session *s);
struct Window {
  Session *session;
  int id = 0, parent = 0;
  bool popup = false, resizable = false, focused = false, preedit = false;
  double x = 0, y = 0, w = 1, h = 1, bar = 0;
  GtkWidget *shell = nullptr, *area = nullptr, *chips = nullptr,
            *status = nullptr, *menubar = nullptr, *tools = nullptr,
            *editor = nullptr, *send = nullptr, *retry = nullptr, *banner = nullptr, *composer = nullptr,
            *notice = nullptr;
  guint resize_timer = 0;
  int aw = 0, ah = 0;
  bool allocated = false;
  std::map<guint, int> held;
  std::unique_ptr<rapp::Visibility> visibility;
  ~Window();
};
struct Block {
  int n;
  std::string label;
  gunichar mark = 0;
};
struct Session {
  FlMethodChannel *channel;
  GtkWindow *main;
  int64_t sid;
  bool closing = false, disconnected = false, sending = false, secure = false;
  bool any_visible = true;
  // Out of the GUI's scope (set_detached_hidden): the windows, and A's new ones, stay out of sight.
  bool scope_hidden = false;
  std::map<int, std::unique_ptr<Window>> windows;
  GtkTextBuffer *buffer = gtk_text_buffer_new(nullptr);
  std::vector<Block> blocks, sent_blocks;
  unsigned editing = 0;
  RappWindows *manager = nullptr;
  std::deque<FlMethodCall *> pending;
  guint pending_idle = 0;
  bool draining = false, send_queued = false;
  std::string sent_text, status, banner, notice_text;
  std::vector<std::pair<std::string, std::string>> notice_actions;
  int64_t notice_epoch = -1;
  double font_size = 15;
  std::string font_family;
  GdkRGBA text_color{.9, .9, .9, 1}, hint_color{.6, .6, .6, 1}, focus_color{0, .784, .325, 1},
          background_color{.035, .035, .04, 1};
  cairo_surface_t *surface = nullptr;
  std::vector<guint8> pixels, gray_pixels;
  cairo_surface_t *gray = nullptr;
  int focus_window = 0;
  std::vector<std::vector<double>> focus_rects;
  double x = 0, y = 0, w = 1, h = 1;
  int selected = 0;
  FlValue *menus = nullptr;
  FlValue *clips = nullptr;
  std::string mode = "color16", density = "adaptive";
  int fps = 15;
  bool smart = false, composer_allowed = true, compose = false, recalling = false;
  double composer_scale = 1;
  ~Session() {
    closing = true;
    if (pending_idle) g_source_remove(pending_idle);
    for (auto *call : pending) {
      if (!call) continue; // a deferred send, not a platform method call
      fl_method_call_respond_error(call, "closed", "The native composer closed", nullptr, nullptr);
      g_object_unref(call);
    }
    pending.clear();
    windows.clear();
    if (surface)
      cairo_surface_destroy(surface);
    if (gray) cairo_surface_destroy(gray);
    if (menus)
      fl_value_unref(menus);
    if (clips)
      fl_value_unref(clips);
    g_object_unref(buffer);
  }
  void emit(const char *method, FlValue *args = nullptr) {
    if (closing)
      return;
    if (!args)
      args = fl_value_new_map();
    setint(args, "sid", sid);
    fl_method_channel_invoke_method(channel, method, args, nullptr, nullptr,
                                    nullptr);
    fl_value_unref(args);
  }
  void recheck_visible() {
    if (closing) return;
    const bool visible = std::any_of(windows.begin(), windows.end(), [](const auto &entry) {
      const auto &w = entry.second;
      return w->visibility && w->visibility->visible();
    });
    if (visible == any_visible) return;
    any_visible = visible;
    auto *args = fl_value_new_map();
    put(args, "visible", fl_value_new_bool(visible));
    emit("window_visible", args);
  }
  std::string draft() {
    if (blocks.empty()) {
      GtkTextIter start, end;
      gtk_text_buffer_get_bounds(buffer, &start, &end);
      g_autofree gchar *plain = gtk_text_buffer_get_text(buffer, &start, &end, FALSE);
      return plain;
    }
    GtkTextIter at;
    gtk_text_buffer_get_start_iter(buffer, &at);
    std::string out;
    while (!gtk_text_iter_is_end(&at)) {
      auto *anchor = gtk_text_iter_get_child_anchor(&at);
      const gunichar mark = anchor ? GPOINTER_TO_UINT(g_object_get_data(G_OBJECT(anchor), "rapp-block-mark")) : 0;
      char utf8[7] = {};
      g_unichar_to_utf8(mark ? mark : gtk_text_iter_get_char(&at), utf8);
      out += utf8;
      gtk_text_iter_forward_char(&at);
    }
    return out;
  }
  void changed() {
    if (editing) return;
    auto *args = fl_value_new_map();
    settext(args, "text", draft());
    emit("draft", args);
  }

};
Window::~Window() {
  visibility.reset();
  preedit = false;
  schedule_composer(session);
  if (resize_timer)
    g_source_remove(resize_timer);
  if (shell) {
    gtk_widget_destroy(shell);
    g_object_unref(shell);
  }
}
FlValue *window_args(Window *w) {
  auto *a = fl_value_new_map();
  setint(a, "window", w->id);
  return a;
}
int keycode(guint key) {
  key = gdk_keyval_to_lower(key);
  const int letters[] = {0,  11, 8,  2,  14, 3, 5,  4,  34, 38, 40, 37, 46,
                         45, 31, 35, 12, 15, 1, 17, 32, 9,  13, 7,  16, 6};
  if (key >= 'a' && key <= 'z')
    return letters[key - 'a'];
  const std::map<guint, int> keys = {{'1', 18},
                                     {'2', 19},
                                     {'3', 20},
                                     {'4', 21},
                                     {'5', 23},
                                     {'6', 22},
                                     {'7', 26},
                                     {'8', 28},
                                     {'9', 25},
                                     {'0', 29},
                                     {' ', 49},
                                     {'-', 27},
                                     {'=', 24},
                                     {'[', 33},
                                     {']', 30},
                                     {'\\', 42},
                                     {';', 41},
                                     {'\'', 39},
                                     {'`', 50},
                                     {',', 43},
                                     {'.', 47},
                                     {'/', 44},
                                     {GDK_KEY_Return, 36},
                                     {GDK_KEY_KP_Enter, 76},
                                     {GDK_KEY_Escape, 53},
                                     {GDK_KEY_BackSpace, 51},
                                     {GDK_KEY_Tab, 48},
                                     {GDK_KEY_ISO_Left_Tab, 48},
                                     {GDK_KEY_Left, 123},
                                     {GDK_KEY_Right, 124},
                                     {GDK_KEY_Down, 125},
                                     {GDK_KEY_Up, 126},
                                     {GDK_KEY_Home, 115},
                                     {GDK_KEY_End, 119},
                                     {GDK_KEY_Page_Up, 116},
                                     {GDK_KEY_Page_Down, 121},
                                     {GDK_KEY_Delete, 117},
                                     {GDK_KEY_F1, 122},
                                     {GDK_KEY_F2, 120},
                                     {GDK_KEY_F3, 99},
                                     {GDK_KEY_F4, 118},
                                     {GDK_KEY_F5, 96},
                                     {GDK_KEY_F6, 97},
                                     {GDK_KEY_F7, 98},
                                     {GDK_KEY_F8, 100},
                                     {GDK_KEY_F9, 101},
                                     {GDK_KEY_F10, 109},
                                     {GDK_KEY_F12, 111}};
  auto it = keys.find(key);
  return it == keys.end() ? -1 : it->second;
}
void key(Session *s, int code, int mods, bool down) {
  auto *a = fl_value_new_map();
  setint(a, "keyCode", code);
  setint(a, "modifiers", mods);
  put(a, "down", fl_value_new_bool(down));
  s->emit("key", a);
}
int modifiers(guint state) {
  return (state & GDK_SHIFT_MASK ? 1 << 17 : 0) |
         (state & GDK_CONTROL_MASK ? 1 << 20 : 0) |
         (state & GDK_MOD1_MASK ? 1 << 19 : 0);
}
void release(Window *w) {
  for (auto held : w->held)
    key(w->session, held.second, 0, false);
  w->held.clear();
}
void coords(Window *w, double x, double y, double &rx, double &ry) {
  const double scale =
      std::min(gtk_widget_get_allocated_width(w->area) / w->w,
               gtk_widget_get_allocated_height(w->area) / (w->h - w->bar));
  const double ox =
      (gtk_widget_get_allocated_width(w->area) - w->w * scale) / 2;
  const double oy =
      (gtk_widget_get_allocated_height(w->area) - (w->h - w->bar) * scale) / 2;
  rx = std::clamp((x - ox) / scale, 0., w->w);
  ry = std::clamp((y - oy) / scale + w->bar, w->bar, w->h);
}
void mouse(Window *w, const char *kind, guint button, double x, double y,
           int clicks) {
  if (w->session->disconnected)
    return;
  auto *a = window_args(w);
  double rx, ry;
  coords(w, x, y, rx, ry);
  settext(a, "kind", kind);
  settext(a, "button", button == 3 ? "right" : "left");
  put(a, "x", fl_value_new_float(rx));
  put(a, "y", fl_value_new_float(ry));
  setint(a, "clicks", clicks);
  w->session->emit("mouse", a);
}
void composer_action(Session *s, const char *action) {
  auto *args = fl_value_new_map();
  settext(args, "action", action);
  settext(args, "text", s->draft());
  s->emit("composer_action", args);
}
std::string css_color(const GdkRGBA &color) {
  g_autofree gchar *value = gdk_rgba_to_string(&color);
  return value;
}
GdkRGBA argb(FlValue *value) {
  const auto color = static_cast<uint32_t>(integer(value));
  return GdkRGBA{((color >> 16) & 255) / 255., ((color >> 8) & 255) / 255.,
    (color & 255) / 255., ((color >> 24) & 255) / 255.};
}
std::string css_quote(const std::string &value) {
  std::string out = "\"";
  for (const auto c : value) {
    if (c == '\\' || c == '\"') out += '\\';
    if (static_cast<unsigned char>(c) >= 32) out += c;
  }
  return out + "\"";
}
// A mark remains one character to GTK carets/deletion, but its visible widget is
// attached separately to every view of the shared buffer.
struct DraftEdit {
  Session *session;
  explicit DraftEdit(Session *s) : session(s) {
    if (!session->editing++) gtk_text_buffer_begin_user_action(session->buffer);
  }
  ~DraftEdit() {
    if (!--session->editing) {
      gtk_text_buffer_end_user_action(session->buffer);
      session->changed();
    }
  }
};
Block parse_block(FlValue *value) {
  const auto code = integer(get(value, "mark"));
  const auto mark = ((code >= 0xfdd0 && code <= 0xfdef) || (code >= 0xe900 && code <= 0xea5f)) ? code : 0;
  return {static_cast<int>(integer(get(value, "n"))), text(get(value, "label")), static_cast<gunichar>(mark)};
}
void add_blocks(Session *s, FlValue *blocks) {
  if (!blocks || fl_value_get_type(blocks) != FL_VALUE_TYPE_LIST) return;
  for (size_t i = 0; i < fl_value_get_length(blocks); ++i) {
    const auto block = parse_block(fl_value_get_list_value(blocks, i));
    // Dart may reuse a mark after a previous block was dropped by a recall or
    // handoff. Its current metadata is authoritative; never show the old label.
    if (block.mark) s->blocks.erase(std::remove_if(s->blocks.begin(), s->blocks.end(),
      [&](const auto &b) { return b.mark == block.mark && b.n != block.n; }), s->blocks.end());
    auto old = std::find_if(s->blocks.begin(), s->blocks.end(), [&](const auto &b) { return b.n == block.n; });
    if (old == s->blocks.end()) s->blocks.push_back(block); else *old = block;
  }
}
void style_chip(GtkWidget *chip, Session *s) {
  auto *css = gtk_css_provider_new();
  const auto rule = "button { background-color: transparent; background-image: none; box-shadow: none; "
    "border: 1px dashed " + css_color(s->hint_color) + "; border-radius: 4px; padding: 1px 6px; margin: 1px 2px; "
    "color: " + css_color(s->text_color) + "; font-size: " + std::to_string(s->font_size * s->composer_scale) + "px; " +
    (s->font_family.empty() ? "" : "font-family: " + css_quote(s->font_family) + ";") + "}";
  gtk_css_provider_load_from_data(css, rule.c_str(), -1, nullptr);
  auto *context = gtk_widget_get_style_context(chip);
  auto *old = static_cast<GtkStyleProvider *>(g_object_get_data(G_OBJECT(chip), "rapp-chip-css"));
  if (old) gtk_style_context_remove_provider(context, old);
  gtk_style_context_add_provider(context, GTK_STYLE_PROVIDER(css), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
  g_object_set_data_full(G_OBJECT(chip), "rapp-chip-css", css, g_object_unref);
}
void attach_chips(Window *w) {
  if (!w->editor) return;
  auto *s = w->session;
  GtkTextIter at;
  gtk_text_buffer_get_start_iter(s->buffer, &at);
  while (!gtk_text_iter_is_end(&at)) {
    auto *anchor = gtk_text_iter_get_child_anchor(&at);
    if (anchor) {
      const auto mark = GPOINTER_TO_UINT(g_object_get_data(G_OBJECT(anchor), "rapp-block-mark"));
      const auto block = std::find_if(s->blocks.begin(), s->blocks.end(), [&](const auto &b) { return b.mark == mark; });
      if (mark && block != s->blocks.end()) {
        GtkWidget *chip = nullptr;
        GList *widgets = gtk_text_child_anchor_get_widgets(anchor);
        for (auto *item = widgets; item; item = item->next)
          if (gtk_widget_get_parent(GTK_WIDGET(item->data)) == w->editor) chip = GTK_WIDGET(item->data);
        g_list_free(widgets);
        if (!chip) {
          chip = gtk_button_new_with_label(block->label.c_str());
          gtk_widget_set_can_focus(chip, FALSE);
          auto *label = gtk_bin_get_child(GTK_BIN(chip));
          gtk_label_set_ellipsize(GTK_LABEL(label), PANGO_ELLIPSIZE_END);
          gtk_label_set_max_width_chars(GTK_LABEL(label), 24);
          g_object_set_data_full(G_OBJECT(chip), "rapp-chip-anchor", g_object_ref(anchor), g_object_unref);
          g_signal_connect(chip, "clicked", G_CALLBACK(+[](GtkButton *button, gpointer data) {
            auto *s = static_cast<Session *>(data);
            auto *anchor = GTK_TEXT_CHILD_ANCHOR(g_object_get_data(G_OBJECT(button), "rapp-chip-anchor"));
            if (gtk_text_child_anchor_get_deleted(anchor)) return;
            DraftEdit edit(s);
            GtkTextIter start;
            GtkTextIter end;
            gtk_text_buffer_get_iter_at_child_anchor(s->buffer, &start, anchor);
            end = start; gtk_text_iter_forward_char(&end);
            gtk_text_buffer_delete(s->buffer, &start, &end);
          }), s);
          gtk_text_view_add_child_at_anchor(GTK_TEXT_VIEW(w->editor), chip, anchor);
          gtk_widget_show(chip);
        }
        style_chip(chip, s);
      }
    }
    gtk_text_iter_forward_char(&at);
  }
}
void insert_marked(Session *s, GtkTextIter *at, const std::string &value) {
  for (const char *p = value.c_str(); *p;) {
    const char *next = g_utf8_next_char(p);
    const auto code = g_utf8_get_char(p);
    const auto block = std::find_if(s->blocks.begin(), s->blocks.end(), [&](const auto &b) { return b.mark && b.mark == code; });
    if (block != s->blocks.end()) {
      auto *anchor = gtk_text_buffer_create_child_anchor(s->buffer, at);
      g_object_set_data(G_OBJECT(anchor), "rapp-block-mark", GUINT_TO_POINTER(code));
    } else {
      gtk_text_buffer_insert(s->buffer, at, p, next - p);
    }
    p = next;
  }
}
void set_draft(Session *s, const std::string &value) {
  DraftEdit edit(s);
  gtk_text_buffer_set_text(s->buffer, "", 0);
  GtkTextIter at;
  gtk_text_buffer_get_start_iter(s->buffer, &at);
  insert_marked(s, &at, value);
  gtk_text_buffer_place_cursor(s->buffer, &at);
  for (auto &w : s->windows) attach_chips(w.second.get());
}
void copy_draft(GtkTextView *view, bool cut) {
  auto *buffer = gtk_text_view_get_buffer(view);
  GtkTextIter start, end;
  if (gtk_text_buffer_get_selection_bounds(buffer, &start, &end)) {
    // GTK get_text omits child anchors: external copy/cut cannot clone held blocks.
    g_autofree gchar *plain = gtk_text_buffer_get_text(buffer, &start, &end, FALSE);
    gtk_clipboard_set_text(gtk_widget_get_clipboard(GTK_WIDGET(view), GDK_SELECTION_CLIPBOARD), plain, -1);
    if (cut) gtk_text_buffer_delete_selection(buffer, TRUE, TRUE);
  }
  g_signal_stop_emission_by_name(view, cut ? "cut-clipboard" : "copy-clipboard");
}
void refresh_notice(Window *w) {
  if (!w->notice) return;
  auto *s = w->session;
  GList *children = gtk_container_get_children(GTK_CONTAINER(w->notice));
  for (auto *at = children; at; at = at->next) gtk_widget_destroy(GTK_WIDGET(at->data));
  g_list_free(children);
  if (s->notice_text.empty()) { gtk_widget_hide(w->notice); return; }
  auto *label = gtk_label_new(s->notice_text.c_str());
  gtk_label_set_line_wrap(GTK_LABEL(label), TRUE);
  gtk_label_set_xalign(GTK_LABEL(label), 0);
  gtk_box_pack_start(GTK_BOX(w->notice), label, TRUE, TRUE, 4);
  for (const auto &action : s->notice_actions) {
    auto *button = gtk_button_new_with_label(action.second.c_str());
    g_object_set_data_full(G_OBJECT(button), "rapp-notice-action", g_strdup(action.first.c_str()), g_free);
    g_object_set_data_full(G_OBJECT(button), "rapp-notice-epoch", new int64_t(s->notice_epoch),
      +[](gpointer p) { delete static_cast<int64_t *>(p); });
    g_signal_connect(button, "clicked", G_CALLBACK(+[](GtkButton *button, gpointer data) {
      auto *s = static_cast<Session *>(data);
      auto *args = fl_value_new_map();
      settext(args, "action", static_cast<const char *>(g_object_get_data(G_OBJECT(button), "rapp-notice-action")));
      setint(args, "epoch", *static_cast<int64_t *>(g_object_get_data(G_OBJECT(button), "rapp-notice-epoch")));
      s->emit("host_notice_action", args);
    }), s);
    gtk_box_pack_start(GTK_BOX(w->notice), button, FALSE, FALSE, 0);
  }
  gtk_widget_show_all(w->notice);
}
void composer_options(Window *w) {
  auto *s = w->session;
  if (!w->editor) return;
  gtk_widget_set_visible(w->composer, s->composer_allowed);
  gtk_widget_set_visible(w->chips, s->composer_allowed);
  auto *css = gtk_css_provider_new();
  const auto rule = "textview, textview text { background-color: transparent; background-image: none; color: " +
    css_color(s->text_color) + "; font-size: " + std::to_string(s->font_size * s->composer_scale) +
    "px; " + (s->font_family.empty() ? "" : "font-family: " + css_quote(s->font_family) + "; ") + "}";
  gtk_css_provider_load_from_data(css, rule.c_str(), -1, nullptr);
  auto *old = static_cast<GtkStyleProvider *>(g_object_get_data(G_OBJECT(w->editor), "composer-css"));
  auto *context = gtk_widget_get_style_context(w->editor);
  if (old) gtk_style_context_remove_provider(context, old);
  gtk_style_context_add_provider(context, GTK_STYLE_PROVIDER(css), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
  g_object_set_data_full(G_OBJECT(w->editor), "composer-css", css, g_object_unref);
  auto *background = gtk_css_provider_new();
  const auto base = "#rapp-composer { background-color: " + css_color(s->background_color) + "; }";
  gtk_css_provider_load_from_data(background, base.c_str(), -1, nullptr);
  auto *container = gtk_widget_get_style_context(w->composer);
  auto *previous = static_cast<GtkStyleProvider *>(g_object_get_data(G_OBJECT(w->composer), "composer-background"));
  if (previous) gtk_style_context_remove_provider(container, previous);
  gtk_style_context_add_provider(container, GTK_STYLE_PROVIDER(background), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
  g_object_set_data_full(G_OBJECT(w->composer), "composer-background", background, g_object_unref);
  attach_chips(w);
}
void refresh_chips(Session *s);
void send_draft(Session *s) {
  if (s->disconnected) return;
  if (!s->draining && (composing(s) || !s->pending.empty())) {
    if (!s->send_queued) { s->send_queued = true; s->pending.push_back(nullptr); }
    schedule_composer(s);
    return;
  }
  if (s->sending) return;
  auto draft = s->draft();
  s->sending = true;
  s->sent_text = draft;
  s->sent_blocks = s->blocks;
  auto *a = fl_value_new_map();
  settext(a, "text", draft);
  s->emit("composer_send", a);
}
void refresh_chips(Session *s) {
  for (auto &entry : s->windows) {
    Window *w = entry.second.get();
    if (!w->chips)
      continue;
    GList *children = gtk_container_get_children(GTK_CONTAINER(w->chips));
    for (GList *c = children; c; c = c->next)
      gtk_widget_destroy(GTK_WIDGET(c->data));
    g_list_free(children);
    attach_chips(w);
    for (const auto &b : s->blocks) {
      if (b.mark) continue;
      auto *button = gtk_button_new_with_label((b.label + " ×").c_str());
      g_object_set_data(G_OBJECT(button), "block", GINT_TO_POINTER(b.n));
      g_signal_connect(
          button, "clicked",
          reinterpret_cast<GCallback>(+[](GtkButton *button, gpointer data) {
            auto *s = static_cast<Session *>(data);
            int n =
                GPOINTER_TO_INT(g_object_get_data(G_OBJECT(button), "block"));
            s->blocks.erase(
                std::remove_if(s->blocks.begin(), s->blocks.end(),
                               [n](const Block &b) { return b.n == n; }),
                s->blocks.end());
            auto *a = fl_value_new_map();
            setint(a, "block", n);
            s->emit("composer_drop_block", a);
            refresh_chips(s);
          }),
          s);
      gtk_box_pack_start(GTK_BOX(w->chips), button, FALSE, FALSE, 0);
    }
    gtk_widget_show_all(w->chips);
  }
}
void drop_files(GtkWidget *, GdkDragContext *context, gint, gint,
                GtkSelectionData *data, guint, guint time, gpointer opaque) {
  auto *s = static_cast<Session *>(opaque);
  auto *a = fl_value_new_map();
  auto *files = fl_value_new_list();
  gchar **uris = gtk_selection_data_get_uris(data);
  if (uris) {
    for (int i = 0; uris[i]; i++) {
      gchar *f = g_filename_from_uri(uris[i], nullptr, nullptr);
      if (f) {
        fl_value_append_take(files, fl_value_new_string(f));
        g_free(f);
      }
    }
    g_strfreev(uris);
  }
  const bool ok = fl_value_get_length(files) > 0;
  put(a, "files", files);
  s->emit("drop_files", a);
  gtk_drag_finish(context, ok, FALSE, time);
}
void install_drop(GtkWidget *widget, Session *s) {
  GtkTargetEntry types[] = {{const_cast<char *>("text/uri-list"), 0, 0}};
  gtk_drag_dest_set(widget, GTK_DEST_DEFAULT_ALL, types, 1, GDK_ACTION_COPY);
  g_signal_connect(widget, "drag-data-received",
                   reinterpret_cast<GCallback>(drop_files), s);
}
void fill_menu(GtkWidget *menu, FlValue *items, Session *s,
               const std::vector<int> &prefix) {
  if (!items || fl_value_get_type(items) != FL_VALUE_TYPE_LIST)
    return;
  for (size_t i = 0; i < fl_value_get_length(items); i++) {
    auto *m = fl_value_get_list_value(items, i);
    auto *sep = get(m, "separator");
    auto *item = sep && fl_value_get_bool(sep)
                     ? gtk_separator_menu_item_new()
                     : gtk_menu_item_new_with_label(text(get(m, "title")));
    gtk_menu_shell_append(GTK_MENU_SHELL(menu), item);
    auto *enabled = get(m, "enabled");
    if (enabled)
      gtk_widget_set_sensitive(item, fl_value_get_bool(enabled));
    auto path = prefix;
    path.push_back(i);
    auto *children = get(m, "children");
    if (children && fl_value_get_length(children) > 0) {
      auto *sub = gtk_menu_new();
      fill_menu(sub, children, s, path);
      gtk_menu_item_set_submenu(GTK_MENU_ITEM(item), sub);
    } else {
      auto *payload = fl_value_new_list();
      for (int index : path)
        fl_value_append_take(payload, fl_value_new_int(index));
      g_object_set_data_full(G_OBJECT(item), "path", payload,
                             reinterpret_cast<GDestroyNotify>(fl_value_unref));
      g_signal_connect(
          item, "activate",
          reinterpret_cast<GCallback>(+[](GtkMenuItem *item, gpointer data) {
            auto *a = fl_value_new_map();
            put(a, "path",
                fl_value_ref(static_cast<FlValue *>(
                    g_object_get_data(G_OBJECT(item), "path"))));
            static_cast<Session *>(data)->emit("menu_pick", a);
          }),
          s);
    }
  }
}
void menus(Window *w) {
  if (!w->menubar)
    return;
  GList *list = gtk_container_get_children(GTK_CONTAINER(w->menubar));
  for (GList *i = list; i; i = i->next)
    gtk_widget_destroy(GTK_WIDGET(i->data));
  g_list_free(list);
  fill_menu(w->menubar, w->session->menus, w->session, {});
  gtk_widget_show_all(w->menubar);
}
void tool_item(GtkWidget *menu, const char *label, Session *s,
               const char *method, FlValue *args) {
  auto *item = gtk_menu_item_new_with_label(label);
  gtk_menu_shell_append(GTK_MENU_SHELL(menu), item);
  g_object_set_data_full(G_OBJECT(item), "args", args,
                         reinterpret_cast<GDestroyNotify>(fl_value_unref));
  g_object_set_data_full(G_OBJECT(item), "method", g_strdup(method), g_free);
  g_signal_connect(
      item, "activate",
      reinterpret_cast<GCallback>(+[](GtkMenuItem *item, gpointer p) {
        auto *args =
            static_cast<FlValue *>(g_object_get_data(G_OBJECT(item), "args"));
        static_cast<Session *>(p)->emit(
            static_cast<const char *>(
                g_object_get_data(G_OBJECT(item), "method")),
            fl_value_ref(args));
      }),
      s);
}
void tools_menu(Window *w) {
  if (!w->tools)
    return;
  auto *s = w->session;
  auto *menu = gtk_menu_new();
  auto choice = [&](const char *label, const char *mode, const char *density,
                    int fps) {
    auto *a = fl_value_new_map();
    settext(a, "mode", mode);
    settext(a, "density", density);
    setint(a, "fps", fps);
    tool_item(menu, label, s, "set_stream", a);
  };
  choice(rapp::word(rapp::Word::presetLeast), "duogray", "adaptive", 1);
  choice(rapp::word(rapp::Word::presetSharpest), "color16", "original", 15);
  auto *smart = fl_value_new_map();
  settext(smart, "mode", "color16");
  settext(smart, "density", "adaptive");
  setint(smart, "fps", 15);
  put(smart, "smart", fl_value_new_bool(true));
  tool_item(menu,
            (std::string(s->smart ? "✓ " : "") + rapp::word(rapp::Word::presetSmart)).c_str(),
            s, "set_stream", smart);
  const std::pair<const char *, rapp::Word> modes[] = {
      {"duogray", rapp::Word::modeDuoGray},
      {"duocolor", rapp::Word::modeDuoColor},
      {"color16", rapp::Word::modeColor16}};
  for (const auto &value : modes)
    choice((std::string(value.first == s->mode ? "✓ " : "") + rapp::word(value.second))
               .c_str(),
           value.first, s->density.c_str(), s->fps);
  const std::pair<const char *, rapp::Word> densities[] = {
      {"saver1x", rapp::Word::densitySaver},
      {"adaptive", rapp::Word::densityAdaptive},
      {"original", rapp::Word::densityOriginal}};
  for (const auto &value : densities)
    choice((std::string(value.first == s->density ? "✓ " : "") + rapp::word(value.second))
               .c_str(),
           s->mode.c_str(), value.first, s->fps);
  for (int fps : {1, 5, 15, 30})
    choice(
        (std::string(fps == s->fps ? "✓ " : "") + std::to_string(fps) + " fps")
            .c_str(),
        s->mode.c_str(), s->density.c_str(), fps);
  auto *a = fl_value_new_map();
  setint(a, "window", w->id);
  tool_item(menu, rapp::word(rapp::Word::moveTopLeft), s, "move_top_left", a);
  auto *history = gtk_menu_item_new_with_label(rapp::word(rapp::Word::remoteClipboard));
  auto *sub = gtk_menu_new();
  gtk_menu_item_set_submenu(GTK_MENU_ITEM(history), sub);
  gtk_menu_shell_append(GTK_MENU_SHELL(menu), history);
  if (s->clips)
    for (size_t i = 0; i < fl_value_get_length(s->clips); i++) {
      auto *c = fl_value_get_list_value(s->clips, i);
      auto *item = gtk_menu_item_new_with_label(text(get(c, "title")));
      gtk_menu_shell_append(GTK_MENU_SHELL(sub), item);
      auto *actions = gtk_menu_new();
      gtk_menu_item_set_submenu(GTK_MENU_ITEM(item), actions);
      gtk_widget_set_sensitive(item, fl_value_get_bool(get(c, "pickable")));
      for (bool insert : {false, true}) {
        auto *args = fl_value_new_map();
        setint(args, "clip", integer(get(c, "id")));
        put(args, "insert", fl_value_new_bool(insert));
        tool_item(actions, rapp::word(insert ? rapp::Word::clipInsert : rapp::Word::clipCopyHere), s,
                  "clip_pick", args);
      }
    }
  gtk_widget_show_all(menu);
  gtk_menu_button_set_popup(GTK_MENU_BUTTON(w->tools), menu);
}
std::unique_ptr<Window> create_window(Session *s, int id, bool popup,
                                      Window *parent) {
  auto w = std::make_unique<Window>();
  w->session = s;
  w->id = id;
  w->popup = popup;
  w->area = gtk_drawing_area_new();
  gtk_widget_set_can_focus(w->area, TRUE);
  gtk_widget_add_events(w->area,
                        GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK |
                            GDK_POINTER_MOTION_MASK | GDK_SCROLL_MASK |
                            GDK_SMOOTH_SCROLL_MASK | GDK_KEY_PRESS_MASK |
                            GDK_KEY_RELEASE_MASK | GDK_FOCUS_CHANGE_MASK);
  if (popup) {
    w->shell = gtk_popover_new(parent->area);
    gtk_popover_set_modal(GTK_POPOVER(w->shell), FALSE);
    gtk_popover_set_position(GTK_POPOVER(w->shell), GTK_POS_BOTTOM);
    gtk_container_add(GTK_CONTAINER(w->shell), w->area);
  } else {
    w->shell = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    w->visibility = std::make_unique<rapp::Visibility>(w->shell, [s] { s->recheck_visible(); });
    gtk_window_set_application(GTK_WINDOW(w->shell),
                               gtk_window_get_application(s->main));
    auto *root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_container_add(GTK_CONTAINER(w->shell), root);
    w->banner = gtk_label_new(s->banner.c_str());
    gtk_box_pack_start(GTK_BOX(root), w->banner, FALSE, FALSE, 0);
    w->notice = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 4);
    gtk_box_pack_start(GTK_BOX(root), w->notice, FALSE, FALSE, 0);
    w->menubar = gtk_menu_bar_new();
    gtk_box_pack_start(GTK_BOX(root), w->menubar, FALSE, FALSE, 0);
    auto *toolbar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 4);
    gtk_box_pack_start(GTK_BOX(root), toolbar, FALSE, FALSE, 0);
    auto *attach = gtk_button_new_with_label(rapp::word(rapp::Word::putBack));
    gtk_box_pack_start(GTK_BOX(toolbar), attach, FALSE, FALSE, 0);
    g_signal_connect(attach, "clicked",
                     reinterpret_cast<GCallback>(+[](GtkButton *, gpointer p) {
                       static_cast<Session *>(p)->emit("attach");
                     }),
                     s);
    auto *copy = gtk_button_new_with_label(rapp::word(rapp::Word::copy));
    gtk_box_pack_start(GTK_BOX(toolbar), copy, FALSE, FALSE, 0);
    g_signal_connect(copy, "clicked",
                     reinterpret_cast<GCallback>(+[](GtkButton *, gpointer p) {
                       auto *s = static_cast<Session *>(p);
                       key(s, 8, 1 << 20, true);
                       key(s, 8, 1 << 20, false);
                     }),
                     s);
    auto *file = gtk_button_new_with_label(rapp::word(rapp::Word::attach));
    gtk_box_pack_start(GTK_BOX(toolbar), file, FALSE, FALSE, 0);
    g_signal_connect(file, "clicked",
                     reinterpret_cast<GCallback>(+[](GtkButton *, gpointer p) {
                       static_cast<Session *>(p)->emit("composer_attach");
                     }),
                     s);
    w->tools = gtk_menu_button_new();
    gtk_button_set_label(GTK_BUTTON(w->tools), rapp::word(rapp::Word::qualityClipboard));
    gtk_box_pack_start(GTK_BOX(toolbar), w->tools, FALSE, FALSE, 0);
    auto *cancel = gtk_button_new_with_label(rapp::word(rapp::Word::cancelTransfer));
    gtk_box_pack_start(GTK_BOX(toolbar), cancel, FALSE, FALSE, 0);
    g_signal_connect(cancel, "clicked",
                     reinterpret_cast<GCallback>(+[](GtkButton *, gpointer p) {
                       static_cast<Session *>(p)->emit("cancel_transfer");
                     }),
                     s);
    gtk_box_pack_start(GTK_BOX(root), w->area, TRUE, TRUE, 0);
    w->chips = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 4);
    gtk_box_pack_start(GTK_BOX(root), w->chips, FALSE, FALSE, 0);
    auto *input = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 4);
    w->composer = input;
    gtk_widget_set_name(input, "rapp-composer");
    gtk_box_pack_start(GTK_BOX(root), input, FALSE, FALSE, 0);
    auto *scroll = gtk_scrolled_window_new(nullptr, nullptr);
    gtk_widget_set_size_request(scroll, -1, 60);
    auto *editor = gtk_text_view_new_with_buffer(s->buffer);
    w->editor = editor;
    gtk_container_add(GTK_CONTAINER(scroll), editor);
    gtk_text_view_set_wrap_mode(GTK_TEXT_VIEW(editor), GTK_WRAP_WORD_CHAR);
    gtk_box_pack_start(GTK_BOX(input), rapp::wrap_gtk_candidates(GTK_TEXT_VIEW(editor), scroll), TRUE, TRUE, 0);
    g_signal_connect(editor, "preedit-changed", G_CALLBACK(+[](GtkTextView *, const gchar *value, gpointer data) {
      auto *w = static_cast<Window *>(data);
      w->preedit = value && *value;
      if (!w->preedit) schedule_composer(w->session);
    }), w.get());
    g_signal_connect(editor, "copy-clipboard", G_CALLBACK(+[](GtkTextView *view, gpointer) { copy_draft(view, false); }), nullptr);
    g_signal_connect(editor, "cut-clipboard", G_CALLBACK(+[](GtkTextView *view, gpointer) { copy_draft(view, true); }), nullptr);
    g_signal_connect(
        editor, "paste-clipboard",
        reinterpret_cast<GCallback>(+[](GtkTextView *v, gpointer p) {
          g_signal_stop_emission_by_name(v, "paste-clipboard");
          static_cast<Session *>(p)->emit("composer_paste");
        }),
        s);
    g_signal_connect(
        editor, "key-press-event",
        reinterpret_cast<GCallback>(+[](GtkWidget *v, GdkEventKey *e,
                                        gpointer p) -> gboolean {
          auto *w = static_cast<Window *>(p);
          auto *s = w->session;
          const bool composing = w->preedit;
          if (gtk_text_view_im_context_filter_keypress(GTK_TEXT_VIEW(v), e)) return TRUE;
          // An IME can decline a key while it still owns the preedit. Let the
          // text view handle it without recalling history or queuing a send.
          if (composing || w->preedit) return FALSE;
          const bool ctrl = e->state & GDK_CONTROL_MASK;
          if (ctrl && !(e->state & (GDK_SHIFT_MASK | GDK_MOD1_MASK)) &&
              (e->keyval == GDK_KEY_Return || e->keyval == GDK_KEY_KP_Enter)) {
            if (!s->disconnected) gtk_widget_grab_focus(w->area);
            return TRUE;
          }
          if (ctrl && (e->keyval == GDK_KEY_equal || e->keyval == GDK_KEY_plus ||
                       e->keyval == GDK_KEY_minus || e->keyval == GDK_KEY_0)) {
            composer_action(s, e->keyval == GDK_KEY_minus ? "zoom-" : e->keyval == GDK_KEY_0 ? "zoom0" : "zoom+");
            return TRUE;
          }
          if (!(e->state & (GDK_CONTROL_MASK | GDK_MOD1_MASK | GDK_SHIFT_MASK)) &&
              (e->keyval == GDK_KEY_Up || e->keyval == GDK_KEY_Down)) {
            GtkTextIter at;
            gtk_text_buffer_get_iter_at_mark(s->buffer, &at, gtk_text_buffer_get_insert(s->buffer));
            if ((e->keyval == GDK_KEY_Up && gtk_text_iter_get_line(&at) == 0) ||
                (e->keyval == GDK_KEY_Down && gtk_text_iter_get_line(&at) == gtk_text_buffer_get_line_count(s->buffer) - 1)) {
              // Up always asks (the app keeps the text being written); Down only while a record is shown.
              if (e->keyval == GDK_KEY_Up || s->recalling) {
                composer_action(s, e->keyval == GDK_KEY_Up ? "up" : "down");
                return TRUE;
              }
            }
          }
          if (e->keyval == GDK_KEY_Return || e->keyval == GDK_KEY_KP_Enter) {
            if (!(e->state & GDK_SHIFT_MASK)) {
              send_draft(s);
              return TRUE;
            }
          }
          if ((e->state & GDK_CONTROL_MASK) &&
              gdk_keyval_to_lower(e->keyval) == GDK_KEY_q) {
            s->emit("close");
            return TRUE;
          }
          if ((e->state & GDK_CONTROL_MASK) &&
              gdk_keyval_to_lower(e->keyval) == GDK_KEY_v)
            return FALSE;
          return FALSE;
        }),
        w.get());
    install_drop(editor, s);
    auto *send = gtk_button_new_with_label(rapp::word(rapp::Word::send));
    w->send = send;
    gtk_box_pack_start(GTK_BOX(input), send, FALSE, FALSE, 0);
    g_signal_connect(send, "clicked",
                     reinterpret_cast<GCallback>(+[](GtkButton *, gpointer p) {
                       send_draft(static_cast<Session *>(p));
                     }),
                     s);
    w->retry = gtk_button_new_with_label(rapp::word(rapp::Word::retryFailed));
    gtk_box_pack_start(GTK_BOX(input), w->retry, FALSE, FALSE, 0);
    g_signal_connect(w->retry, "clicked",
      reinterpret_cast<GCallback>(+[](GtkButton *, gpointer p) {
        auto *s = static_cast<Session *>(p);
        if (!s->sending && !s->disconnected) { s->sending = true; s->emit("composer_retry"); }
      }), s);
    w->status = gtk_label_new(s->status.c_str());
    gtk_box_pack_start(GTK_BOX(root), w->status, FALSE, FALSE, 0);
    g_signal_connect(w->shell, "delete-event",
                     reinterpret_cast<GCallback>(
                         +[](GtkWidget *, GdkEvent *, gpointer p) -> gboolean {
                           static_cast<Session *>(p)->emit("close");
                           return TRUE;
                         }),
                     s);
  }
  g_object_ref_sink(w->shell);
  auto *raw = w.get();
  if (!popup)
    g_signal_connect(w->shell, "focus-in-event",
                     reinterpret_cast<GCallback>(
                         +[](GtkWidget *, GdkEvent *, gpointer p) -> gboolean {
                           auto *w = static_cast<Window *>(p);
                           w->session->selected = w->id;
                           w->session->emit("select_window", window_args(w));
                           return FALSE;
                         }),
                     raw);
  g_signal_connect(
      w->area, "draw",
      reinterpret_cast<GCallback>(+[](GtkWidget *widget, cairo_t *cr,
                                      gpointer p) -> gboolean {
        auto *w = static_cast<Window *>(p);
        auto *s = w->session;
        cairo_set_source_rgb(cr, .035, .035, .04);
        cairo_paint(cr);
        if (!s->surface)
          return TRUE;
        double z =
            std::min(gtk_widget_get_allocated_width(widget) / w->w,
                     gtk_widget_get_allocated_height(widget) / (w->h - w->bar));
        cairo_translate(
            cr, (gtk_widget_get_allocated_width(widget) - w->w * z) / 2,
            (gtk_widget_get_allocated_height(widget) - (w->h - w->bar) * z) /
                2);
        cairo_rectangle(cr, 0, 0, w->w * z, (w->h - w->bar) * z);
        cairo_clip(cr);
        cairo_scale(cr, z, z);
        cairo_translate(cr, s->x - w->x, s->y - w->y - w->bar);
        cairo_scale(cr, s->w / cairo_image_surface_get_width(s->surface),
                    s->h / cairo_image_surface_get_height(s->surface));
        const bool focused = w->focused && s->focus_window == w->id && !s->focus_rects.empty();
        if (focused && !s->gray) {
          s->gray_pixels = s->pixels;
          for (size_t i = 0; i + 3 < s->gray_pixels.size(); i += 4) {
            auto *v = &s->gray_pixels[i];
            const guint8 l = (77 * v[2] + 150 * v[1] + 29 * v[0]) / 256;
            v[0] = v[1] = v[2] = l;
          }
          s->gray = cairo_image_surface_create_for_data(s->gray_pixels.data(), CAIRO_FORMAT_ARGB32,
            cairo_image_surface_get_width(s->surface), cairo_image_surface_get_height(s->surface),
            cairo_image_surface_get_stride(s->surface));
        }
        cairo_set_source_surface(cr, focused ? s->gray : s->surface, 0, 0);
        cairo_paint(cr);
        if (focused) {
          const double sx = cairo_image_surface_get_width(s->surface) / s->w;
          const double sy = cairo_image_surface_get_height(s->surface) / s->h;
          cairo_save(cr);
          for (const auto &r : s->focus_rects)
            cairo_rectangle(cr, (w->x + r[0] - s->x) * sx, (w->y + r[1] - s->y) * sy, r[2] * sx, r[3] * sy);
          cairo_clip(cr);
          cairo_set_source_surface(cr, s->surface, 0, 0);
          cairo_paint(cr);
          cairo_restore(cr);
          // Same temporary debug frames as Flutter's focus_gray.dart.
          gdk_cairo_set_source_rgba(cr, &s->focus_color);
          cairo_set_line_width(cr, 2 * sx / z);
          for (const auto &r : s->focus_rects) {
            cairo_rectangle(cr, (w->x + r[0] - s->x) * sx, (w->y + r[1] - s->y) * sy, r[2] * sx, r[3] * sy);
            cairo_stroke(cr);
          }
        }
        return TRUE;
      }),
      raw);
  g_signal_connect(
      w->area, "button-press-event",
      reinterpret_cast<GCallback>(
          +[](GtkWidget *widget, GdkEventButton *e, gpointer p) -> gboolean {
            auto *w = static_cast<Window *>(p);
            if (e->button != 1 && e->button != 3)
              return FALSE;
            gtk_widget_grab_focus(widget);
            w->session->selected = w->id;
            w->session->emit("select_window", window_args(w));
            mouse(w, "down", e->button, e->x, e->y,
                  e->type == GDK_2BUTTON_PRESS   ? 2
                  : e->type == GDK_3BUTTON_PRESS ? 3
                                                 : 1);
            return TRUE;
          }),
      raw);
  g_signal_connect(
      w->area, "button-release-event",
      reinterpret_cast<GCallback>(
          +[](GtkWidget *, GdkEventButton *e, gpointer p) -> gboolean {
            mouse(static_cast<Window *>(p), "up", e->button, e->x, e->y, 1);
            return TRUE;
          }),
      raw);
  g_signal_connect(
      w->area, "motion-notify-event",
      reinterpret_cast<GCallback>(
          +[](GtkWidget *, GdkEventMotion *e, gpointer p) -> gboolean {
            mouse(static_cast<Window *>(p),
                  (e->state & (GDK_BUTTON1_MASK | GDK_BUTTON3_MASK)) ? "drag"
                                                                     : "move",
                  e->state & GDK_BUTTON3_MASK ? 3 : 1, e->x, e->y, 1);
            return TRUE;
          }),
      raw);
  g_signal_connect(
      w->area, "scroll-event",
      reinterpret_cast<GCallback>(+[](GtkWidget *, GdkEventScroll *e,
                                      gpointer p) -> gboolean {
        auto *w = static_cast<Window *>(p);
        double dx = 0, dy = 0;
        gdk_event_get_scroll_deltas(reinterpret_cast<GdkEvent *>(e), &dx, &dy);
        if (e->direction == GDK_SCROLL_UP)
          dy = -1;
        if (e->direction == GDK_SCROLL_DOWN)
          dy = 1;
        if (e->direction == GDK_SCROLL_LEFT)
          dx = -1;
        if (e->direction == GDK_SCROLL_RIGHT)
          dx = 1;
        auto *a = window_args(w);
        double x, y;
        coords(w, e->x, e->y, x, y);
        put(a, "x", fl_value_new_float(x));
        put(a, "y", fl_value_new_float(y));
        put(a, "dx", fl_value_new_float(-dx * 10));
        put(a, "dy", fl_value_new_float(-dy * 10));
        w->session->emit("scroll", a);
        return TRUE;
      }),
      raw);
  g_signal_connect(w->area, "key-press-event",
                   reinterpret_cast<GCallback>(+[](GtkWidget *, GdkEventKey *e,
                                                   gpointer p) -> gboolean {
                     auto *w = static_cast<Window *>(p);
                     if (w->session->disconnected ||
                         e->state & (GDK_SUPER_MASK | GDK_META_MASK))
                       return FALSE;
                     if ((e->state & GDK_CONTROL_MASK) &&
                         gdk_keyval_to_lower(e->keyval) == GDK_KEY_q) {
                       w->session->emit("close");
                       return TRUE;
                     }
                     const bool ctrl_enter = (e->state & GDK_CONTROL_MASK) &&
                       !(e->state & (GDK_SHIFT_MASK | GDK_MOD1_MASK)) &&
                       (e->keyval == GDK_KEY_Return || e->keyval == GDK_KEY_KP_Enter);
                     const auto letter = gdk_keyval_to_unicode(e->keyval);
                     const bool compose_letter = w->session->compose && !w->session->secure &&
                       !(e->state & (GDK_CONTROL_MASK | GDK_MOD1_MASK)) && g_unichar_isalpha(letter);
                     if (w->editor && w->session->composer_allowed && (ctrl_enter || compose_letter)) {
                       release(w);
                       gtk_widget_grab_focus(w->editor);
                       composer_action(w->session, compose_letter ? "compose" : "open");
                       if (compose_letter) {
                         if (!gtk_text_view_im_context_filter_keypress(GTK_TEXT_VIEW(w->editor), e)) {
                           char text[7] = {};
                           g_unichar_to_utf8(letter, text);
                           gtk_text_buffer_insert_at_cursor(w->session->buffer, text, -1);
                         }
                       }
                       return TRUE;
                     }
                     if (e->keyval == GDK_KEY_F11 && !w->popup) {
                       GdkWindow *gw = gtk_widget_get_window(w->shell);
                       if (gdk_window_get_state(gw) &
                           GDK_WINDOW_STATE_FULLSCREEN)
                         gtk_window_unfullscreen(GTK_WINDOW(w->shell));
                       else
                         gtk_window_fullscreen(GTK_WINDOW(w->shell));
                       return TRUE;
                     }
                     int c = keycode(e->keyval);
                     if (c < 0)
                       return FALSE;
                     w->held[e->hardware_keycode] = c;
                     key(w->session, c, modifiers(e->state), true);
                     return TRUE;
                   }),
                   raw);
  g_signal_connect(w->area, "key-release-event",
                   reinterpret_cast<GCallback>(+[](GtkWidget *, GdkEventKey *e,
                                                   gpointer p) -> gboolean {
                     auto *w = static_cast<Window *>(p);
                     auto it = w->held.find(e->hardware_keycode);
                     if (it == w->held.end())
                       return FALSE;
                     key(w->session, it->second, modifiers(e->state), false);
                     w->held.erase(it);
                     return TRUE;
                   }),
                   raw);
  g_signal_connect(w->area, "focus-out-event",
                   reinterpret_cast<GCallback>(
                       +[](GtkWidget *, GdkEvent *, gpointer p) -> gboolean {
                         release(static_cast<Window *>(p));
                         return FALSE;
                       }),
                   raw);
  if (!popup)
    g_signal_connect(
        w->area, "size-allocate",
        reinterpret_cast<GCallback>(
            +[](GtkWidget *, GtkAllocation *a, gpointer p) {
              auto *w = static_cast<Window *>(p);
              bool changed =
                  w->allocated && (a->width != w->aw || a->height != w->ah);
              w->allocated = true;
              w->aw = a->width;
              w->ah = a->height;
              if (!changed || !w->resizable || w->session->disconnected)
                return;
              if (w->resize_timer)
                g_source_remove(w->resize_timer);
              w->resize_timer = g_timeout_add(
                  200,
                  +[](gpointer p) -> gboolean {
                    auto *w = static_cast<Window *>(p);
                    w->resize_timer = 0;
                    auto *a = window_args(w);
                    setint(a, "w", w->aw);
                    setint(a, "h", w->ah + w->bar);
                    w->session->emit("resize", a);
                    return G_SOURCE_REMOVE;
                  },
                  w);
            }),
        raw);
  install_drop(w->area, s);
  menus(w.get());
  tools_menu(w.get());
  return w;
}
} // namespace
struct RappWindows {
  FlMethodChannel *channel;
  GtkWindow *main;
  std::map<int64_t, std::unique_ptr<Session>> sessions;
};
namespace {
bool composing(Session *s) {
  return std::any_of(s->windows.begin(), s->windows.end(), [](const auto &w) { return w.second->preedit; });
}
void schedule_composer(Session *s) {
  if (s->closing || s->pending.empty() || s->pending_idle || composing(s)) return;
  s->pending_idle = g_idle_add_full(G_PRIORITY_DEFAULT_IDLE, +[](gpointer data) -> gboolean {
    auto *s = static_cast<Session *>(data);
    s->pending_idle = 0;
    while (!s->pending.empty() && !composing(s)) {
      g_autoptr(FlMethodCall) call = s->pending.front();
      s->pending.pop_front();
      if (!call) {
        s->send_queued = false;
        s->draining = true;
        send_draft(s);
        s->draining = false;
        continue;
      }
      const bool attaching = std::string(fl_method_call_get_name(call)) == "attach";
      s->draining = true;
      rapp_windows_method(s->manager, call);
      if (attaching) return G_SOURCE_REMOVE; // the session was destroyed
      s->draining = false;
    }
    return G_SOURCE_REMOVE;
  }, s, nullptr);
}
}
RappWindows *rapp_windows_new(FlMethodChannel *channel, GtkWindow *main) {
  return new RappWindows{channel, main, {}};
}
void rapp_windows_free(RappWindows *w) { delete w; }
bool rapp_windows_method(RappWindows *manager, FlMethodCall *call) {
  const std::string method = fl_method_call_get_name(call);
  if (method != "detach" && method != "attach" && method != "windows" &&
      method != "frame" && method != "raise" && method != "menus" &&
      method != "set_detached_hidden" &&
      method != "composer_insert" && method != "composer_done" &&
      method != "status" && method != "stream" && method != "clips" &&
      method != "focus" && method != "banner" && method != "composer_submitted" &&
      method != "composer_options" && method != "composer_draft" &&
      method != "secure_focus" && method != "host_notice")
    return false;
  auto *args = fl_method_call_get_args(call);
  auto sid = integer(get(args, "sid"));
  auto found = manager->sessions.find(sid);
  if (method == "detach" && found == manager->sessions.end()) {
    auto s = std::make_unique<Session>();
    s->sid = sid;
    s->manager = manager;
    s->channel = manager->channel;
    s->main = manager->main;
    add_blocks(s.get(), get(args, "blocks"));
    ++s->editing;
    set_draft(s.get(), text(get(args, "text")));
    --s->editing;
    g_signal_connect(
        s->buffer, "changed",
        reinterpret_cast<GCallback>(+[](GtkTextBuffer *, gpointer p) {
          auto *s = static_cast<Session *>(p);
          s->changed();
        }),
        s.get());
    manager->sessions[sid] = std::move(s);
    found = manager->sessions.find(sid);
  }
  if (found == manager->sessions.end()) {
    fl_method_call_respond_success(call, nullptr, nullptr);
    return true;
  }
  auto *s = found->second.get();
  s->manager = manager;
  const bool discard = method == "attach" && get(args, "discard") && fl_value_get_bool(get(args, "discard"));
  const bool ordered_edit = method == "composer_insert" || method == "composer_draft" ||
    method == "composer_submitted" || method == "composer_done" || (method == "attach" && !discard);
  if (ordered_edit && !s->draining && (composing(s) || !s->pending.empty())) {
    s->pending.push_back(FL_METHOD_CALL(g_object_ref(call)));
    schedule_composer(s);
    return true;
  }
  if (method == "attach") {
    if (!discard) s->changed(); // final marked draft precedes the response / Flutter ownership
    manager->sessions.erase(found);
    if (!discard) gtk_window_present(manager->main);
  } else if (method == "raise") {
    for (auto &w : s->windows)
      if (!w.second->popup)
        gtk_window_present(GTK_WINDOW(w.second->shell));
  } else if (method == "set_detached_hidden") {
    s->scope_hidden = get(args, "hidden") && fl_value_get_bool(get(args, "hidden"));
    // Popups go before their windows and come back after them; nothing is presented (no focus taken).
    for (int pass = 0; pass < 2; pass++)
      for (auto &w : s->windows)
        if (w.second->popup == (s->scope_hidden == (pass == 0))) {
          if (s->scope_hidden)
            gtk_widget_hide(w.second->shell);
          else
            gtk_widget_show(w.second->shell);
        }
    s->recheck_visible();
  } else if (method == "windows") {
    auto *table = get(args, "windows");
    std::vector<int> ids;
    const auto ordered = ordered_windows(table);
    for (int pass = 0; pass < 2; pass++)
      for (auto *m : ordered) {
        std::string kind = text(get(m, "kind"));
        bool popup = kind != "normal" && kind != "dialog" && kind != "floating";
        if (popup != (pass == 1))
          continue;
        int id = integer(get(m, "id")), parent_id = integer(get(m, "parent"));
        Window *parent = nullptr;
        if (popup) {
          auto it = s->windows.find(parent_id);
          if (it != s->windows.end())
            parent = it->second.get();
          if (!parent)
            continue;
        }
        ids.push_back(id);
        auto it = s->windows.find(id);
        if (it == s->windows.end()) {
          s->windows[id] = create_window(s, id, popup, parent);
          it = s->windows.find(id);
        }
        auto *w = it->second.get();
        bool initial = w->w == 1 && w->h == 1;
        w->parent = parent_id;
        w->x = number(get(m, "x"));
        w->y = number(get(m, "y"));
        w->w = number(get(m, "w"));
        w->h = number(get(m, "h"));
        w->bar = number(get(m, "titleBar"));
        auto *r = get(m, "resizable");
        w->resizable = r && fl_value_get_bool(r);
        auto *focused = get(m, "focused");
        w->focused = focused && fl_value_get_bool(focused);
        if (!popup) {
          gtk_window_set_title(GTK_WINDOW(w->shell), text(get(m, "title")));
          gtk_window_set_resizable(GTK_WINDOW(w->shell), w->resizable);
          if (initial)
            gtk_window_set_default_size(
                GTK_WINDOW(w->shell),
                std::clamp(static_cast<int>(w->w), 240, 1200),
                std::clamp(static_cast<int>(w->h + 130), 240, 900));
        } else {
          GdkRectangle rect{static_cast<int>(w->x - parent->x + w->w / 2),
                            static_cast<int>(w->y - parent->y - parent->bar), 1,
                            1};
          gtk_popover_set_pointing_to(GTK_POPOVER(w->shell), &rect);
          gtk_widget_set_size_request(w->area, w->w, w->h - w->bar);
        }
        if (s->scope_hidden)
          gtk_widget_show_all(gtk_bin_get_child(GTK_BIN(w->shell)));
        else
          gtk_widget_show_all(w->shell);
        composer_options(w);
        refresh_notice(w);
        gtk_widget_queue_draw(w->area);
      }
    // Destroy popups first; their GTK parent may otherwise destroy them twice.
    for (int pass = 0; pass < 2; pass++)
      for (auto it = s->windows.begin(); it != s->windows.end();) {
        if (it->second->popup == (pass == 0) &&
            std::find(ids.begin(), ids.end(), it->first) == ids.end())
          it = s->windows.erase(it);
        else
          ++it;
      }
    s->recheck_visible();
    refresh_chips(s);
  } else if (method == "frame") {
    auto *value = get(args, "bytes");
    if (value && fl_value_get_type(value) == FL_VALUE_TYPE_UINT8_LIST &&
        fl_value_get_length(value) >= 24) {
      auto *bytes = fl_value_get_uint8_list(value);
      uint32_t width, height;
      float rect[4];
      memcpy(&width, bytes, 4);
      memcpy(&height, bytes + 4, 4);
      memcpy(rect, bytes + 8, 16);
      if (width > 0 && height > 0 && width <= 8192 && height <= 8192 &&
          fl_value_get_length(value) ==
              24 + static_cast<size_t>(width) * height * 4) {
        if (s->surface)
          cairo_surface_destroy(s->surface);
        if (s->gray) { cairo_surface_destroy(s->gray); s->gray = nullptr; }
        s->pixels.assign(bytes + 24, bytes + fl_value_get_length(value));
        s->surface = cairo_image_surface_create_for_data(
            s->pixels.data(), CAIRO_FORMAT_ARGB32, width, height, width * 4);
        s->x = rect[0];
        s->y = rect[1];
        s->w = rect[2];
        s->h = rect[3];
        for (auto &w : s->windows)
          gtk_widget_queue_draw(w.second->area);
      }
    }
  } else if (method == "menus") {
    if (s->menus)
      fl_value_unref(s->menus);
    s->menus = get(args, "items") ? fl_value_ref(get(args, "items")) : nullptr;
    for (auto &w : s->windows)
      menus(w.second.get());
  } else if (method == "stream" || method == "clips") {
    if (method == "stream") {
      s->mode = text(get(args, "mode"));
      s->density = text(get(args, "density"));
      s->fps = integer(get(args, "fps"));
      auto *smart = get(args, "smart");
      s->smart = smart && fl_value_get_bool(smart);
    } else {
      if (s->clips)
        fl_value_unref(s->clips);
      s->clips = fl_value_ref(get(args, "clips"));
    }
    for (auto &w : s->windows)
      tools_menu(w.second.get());
  } else if (method == "focus") {
    s->focus_window = integer(get(args, "window"));
    s->focus_rects.clear();
    auto *rects = get(args, "rects");
    if (rects) for (size_t i = 0; i < fl_value_get_length(rects); i++) {
      auto *r = fl_value_get_list_value(rects, i);
      if (fl_value_get_type(r) != FL_VALUE_TYPE_LIST || fl_value_get_length(r) != 4) continue;
      std::vector<double> v;
      for (size_t k = 0; k < 4; k++) v.push_back(number(fl_value_get_list_value(r, k)));
      if (std::all_of(v.begin(), v.end(), [](double x) { return std::isfinite(x); }) && v[2] > 0 && v[3] > 0)
        s->focus_rects.push_back(v);
    }
    for (auto &w : s->windows) gtk_widget_queue_draw(w.second->area);
  } else if (method == "banner") {
    s->banner = text(get(args, "text"));
    for (auto &w : s->windows) if (w.second->banner)
      gtk_label_set_text(GTK_LABEL(w.second->banner), s->banner.c_str());
  } else if (method == "status") {
    s->status = text(get(args, "text"));
    auto *disconnected = get(args, "disconnected");
    if (disconnected && fl_value_get_bool(disconnected)) {
      s->disconnected = true;
      for (auto &w : s->windows)
        release(w.second.get());
    }
    for (auto &w : s->windows) {
      if (w.second->status) gtk_label_set_text(GTK_LABEL(w.second->status), s->status.c_str());
      if (w.second->send) gtk_widget_set_sensitive(w.second->send, !s->disconnected);
      if (w.second->retry) gtk_widget_set_sensitive(w.second->retry, !s->disconnected);
    }
  } else if (method == "composer_insert") {
    DraftEdit edit(s);
    auto *blocks = get(args, "blocks");
    add_blocks(s, blocks);
    gtk_text_buffer_delete_selection(s->buffer, TRUE, TRUE);
    GtkTextIter at;
    gtk_text_buffer_get_iter_at_mark(s->buffer, &at, gtk_text_buffer_get_insert(s->buffer));
    const std::string value = text(get(args, "text"));
    insert_marked(s, &at, value);
    if (blocks && fl_value_get_type(blocks) == FL_VALUE_TYPE_LIST) {
      for (size_t i = 0; i < fl_value_get_length(blocks); ++i) {
        const auto block = parse_block(fl_value_get_list_value(blocks, i));
        if (!block.mark || g_utf8_strchr(value.c_str(), -1, block.mark)) continue;
        char mark[7] = {}; g_unichar_to_utf8(block.mark, mark);
        insert_marked(s, &at, mark);
      }
    }
    gtk_text_buffer_place_cursor(s->buffer, &at);
    refresh_chips(s);
  } else if (method == "secure_focus") {
    s->secure = get(args, "on") && fl_value_get_bool(get(args, "on"));
  } else if (method == "host_notice") {
    const auto epoch = integer(get(args, "epoch"));
    if (epoch < s->notice_epoch) { fl_method_call_respond_success(call, nullptr, nullptr); return true; }
    s->notice_epoch = epoch;
    s->notice_text = text(get(args, "text"));
    s->notice_actions.clear();
    auto *actions = get(args, "actions");
    if (actions && fl_value_get_type(actions) == FL_VALUE_TYPE_LIST) {
      for (size_t i = 0; i < std::min<size_t>(fl_value_get_length(actions), 4); ++i) {
        auto *action = fl_value_get_list_value(actions, i);
        const std::string id = text(get(action, "id"));
        if (id == "dismiss" || id == "desktop" || id == "open" || id == "close")
          s->notice_actions.emplace_back(id, text(get(action, "label")));
      }
    }
    for (auto &w : s->windows) refresh_notice(w.second.get());
  } else if (method == "composer_options") {
    auto *allowed = get(args, "allowed"), *compose = get(args, "compose");
    if (allowed) s->composer_allowed = fl_value_get_bool(allowed);
    if (compose) s->compose = fl_value_get_bool(compose);
    if (get(args, "scale")) s->composer_scale = std::clamp(number(get(args, "scale")), 1., 3.);
    if (get(args, "font_size")) {
      const auto size = number(get(args, "font_size"));
      if (std::isfinite(size)) s->font_size = std::clamp(size, 11., 40.);
    }
    if (get(args, "font_family")) s->font_family = text(get(args, "font_family"));
    if (get(args, "text_color")) s->text_color = argb(get(args, "text_color"));
    if (get(args, "hint_color")) s->hint_color = argb(get(args, "hint_color"));
    if (get(args, "focus_color")) s->focus_color = argb(get(args, "focus_color"));
    if (get(args, "background_color")) s->background_color = argb(get(args, "background_color"));
    for (auto &w : s->windows) { composer_options(w.second.get()); gtk_widget_queue_draw(w.second->area); }
  } else if (method == "composer_draft") {
    set_draft(s, text(get(args, "text")));
    s->recalling = !s->draft().empty();
  } else if (method == "composer_submitted") {
    auto *taken = get(args, "taken"), *retry = get(args, "retry");
    if (!taken || !fl_value_get_bool(taken)) {
      s->sending = false;
    } else if (!retry || !fl_value_get_bool(retry)) {
      DraftEdit edit(s);
      const auto draft = s->draft();
      if (draft.compare(0, s->sent_text.size(), s->sent_text) == 0) {
        GtkTextIter start, end;
        gtk_text_buffer_get_start_iter(s->buffer, &start);
        end = start;
        gtk_text_iter_forward_chars(&end, g_utf8_strlen(s->sent_text.c_str(), -1));
        gtk_text_buffer_delete(s->buffer, &start, &end);
      } else {
        // A taken block cannot be sent again, even if the user edited before its
        // acknowledgement. Preserve their new text and unrelated new anchors.
        GtkTextIter at;
        gtk_text_buffer_get_start_iter(s->buffer, &at);
        while (!gtk_text_iter_is_end(&at)) {
          auto *anchor = gtk_text_iter_get_child_anchor(&at);
          const auto mark = anchor ? GPOINTER_TO_UINT(g_object_get_data(G_OBJECT(anchor), "rapp-block-mark")) : 0;
          const bool taken = mark && std::any_of(s->sent_blocks.begin(), s->sent_blocks.end(), [&](const auto &b) { return b.mark == mark; });
          if (taken) {
            auto end = at; gtk_text_iter_forward_char(&end);
            gtk_text_buffer_delete(s->buffer, &at, &end);
          } else gtk_text_iter_forward_char(&at);
        }
      }
      for (const auto &b : s->sent_blocks)
        s->blocks.erase(std::remove_if(s->blocks.begin(), s->blocks.end(),
          [&](const Block &v) { return v.n == b.n; }), s->blocks.end());
      refresh_chips(s);
    }
  } else if (method == "composer_done") {
    s->status = text(get(args, "failure"));
    for (auto &w : s->windows)
      if (w.second->status)
        gtk_label_set_text(GTK_LABEL(w.second->status), s->status.c_str());
    s->sending = false;
    s->sent_blocks.clear();
    s->sent_text.clear();
    refresh_chips(s);
  }
  fl_method_call_respond_success(call, nullptr, nullptr);
  return true;
}
