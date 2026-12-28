// The rules the Windows (WebView2) and Linux (WebKitGTK) canvas shells share (canvas plan D, Task 2; spec section 10):
// which navigations the canvas page may make, which files it may load, how a call from Dart becomes a script, and
// "the person just tapped". The same rules as plan C's CanvasDecide and CanvasPages (gui/darwin). C++17 and the
// standard library only, so it builds and is tested on the Mac too (scripts/test-canvas-rules.sh).
#pragma once

#include <algorithm>
#include <cstdint>
#include <filesystem>
#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <system_error>

namespace rapp::canvas {

enum class Nav { allow, cancel, act };

/// The canvas page's address.
inline constexpr const char *kPage = "rapp-app://canvas/index.html";

namespace detail {

inline char lower(char c) { return (c >= 'A' && c <= 'Z') ? static_cast<char>(c - 'A' + 'a') : c; }

/// [s] starts with [prefix], ASCII case ignored.
inline bool starts_ci(std::string_view s, std::string_view prefix) {
  if (s.size() < prefix.size()) return false;
  for (size_t i = 0; i < prefix.size(); ++i) {
    if (lower(s[i]) != lower(prefix[i])) return false;
  }
  return true;
}

}  // namespace detail

/// `open`, `place` or `hold` for `rapp-do:open?...` / `rapp-do:place?...` / `rapp-do:hold?...` (the scheme in any case);
/// anything else, `""`. What lies between the colon and the first `?` must be exactly the action:
/// `rapp-do:open/../x`, `rapp-do://open` and `rapp-do:Hold` are not.
inline std::string action(std::string_view url) {
  constexpr std::string_view scheme = "rapp-do:";
  if (!detail::starts_ci(url, scheme)) return "";
  auto rest = url.substr(scheme.size());
  const auto q = rest.find('?');
  const auto name = rest.substr(0, q);
  if (name == "open" || name == "place" || name == "hold") return std::string(name);
  return "";
}

/// [url] is the canvas page itself: scheme and host in any case, the path as it is, no query, no fragment.
inline bool is_page(std::string_view url) {
  constexpr std::string_view head = "rapp-app://canvas/";
  std::string_view page = kPage;
  return url.size() == page.size() && detail::starts_ci(url, head) && url.substr(head.size()) == page.substr(head.size());
}

/// What to do with a navigation to [url]: frames never go anywhere; the page loads; `open` and `place` are acted on
/// (and not loaded) only right after the person tapped or dragged ([tapped]); `hold` only while a press is going on
/// that began a moment ago ([holding], round-table spec section 13: `Taps::holding`); everything else, the web included, is
/// cancelled.
inline Nav decide(std::string_view url, bool main_frame, bool tapped, bool holding) {
  if (!main_frame) return Nav::cancel;
  if (is_page(url)) return Nav::allow;
  const auto a = action(url);
  if (a == "hold") return holding ? Nav::act : Nav::cancel;
  if (!a.empty() && tapped) return Nav::act;
  return Nav::cancel;
}

/// The path under the page folder that [url] asks for (`rapp-app://canvas/...`, scheme and host in any case, a query
/// or fragment dropped): never empty, with no `%`, backslash or NUL, and no empty, `.` or `..` segment. Anything else
/// is nullopt.
inline std::optional<std::string> asset(std::string_view url) {
  constexpr std::string_view head = "rapp-app://canvas/";
  if (!detail::starts_ci(url, head)) return std::nullopt;
  auto path = url.substr(head.size());
  path = path.substr(0, std::min(path.find('?'), path.find('#')));
  if (path.empty() || path.find_first_of(std::string_view("%\\\0", 3)) != std::string_view::npos) return std::nullopt;
  size_t start = 0;
  while (true) {
    const auto slash = path.find('/', start);
    const auto seg = path.substr(start, slash == std::string_view::npos ? std::string_view::npos : slash - start);
    if (seg.empty() || seg == "." || seg == "..") return std::nullopt;
    if (slash == std::string_view::npos) break;
    start = slash + 1;
  }
  return std::string(path);
}

/// The file [url] asks for under [root], links resolved: it must be a regular file and still under [root] once
/// they are. Anything else is nullopt.
inline std::optional<std::filesystem::path> file(std::string_view url, const std::filesystem::path &root) {
  namespace fs = std::filesystem;
  const auto rel = asset(url);
  if (!rel) return std::nullopt;
  std::error_code ec;
  auto base = fs::weakly_canonical(root, ec);
  if (ec) return std::nullopt;
  if (base.filename().empty()) base = base.parent_path();
  const auto p = fs::weakly_canonical(root / fs::u8path(*rel), ec);
  if (ec) return std::nullopt;
  if (std::mismatch(base.begin(), base.end(), p.begin(), p.end()).first != base.end() || p == base) return std::nullopt;
  if (!fs::is_regular_file(p, ec) || ec) return std::nullopt;
  return p;
}

/// The content type for a page file.
/// Compares paths, not strings: on Windows `path::string()` of a non-ASCII name throws, and the runner is built
/// without exceptions.
inline const char *mime(const std::filesystem::path &p) {
  const auto ext = p.extension();
  if (ext == ".html") return "text/html; charset=utf-8";
  if (ext == ".js") return "text/javascript; charset=utf-8";
  if (ext == ".css") return "text/css; charset=utf-8";
  return "application/octet-stream";
}

/// [utf8] as a JavaScript string literal in double quotes: `"` and `\` escaped, bytes below 0x20 as `\u00XX`,
/// U+2028 and U+2029 as `\u2028` and `\u2029` (they end a line in older JavaScript); every other byte as it is.
inline std::string js_string(std::string_view utf8) {
  static constexpr char hex[] = "0123456789abcdef";
  std::string out;
  out.reserve(utf8.size() + 2);
  out += '"';
  for (size_t i = 0; i < utf8.size(); ++i) {
    const auto c = static_cast<unsigned char>(utf8[i]);
    if (c == '"' || c == '\\') {
      out += '\\';
      out += static_cast<char>(c);
    } else if (c < 0x20) {
      out += "\\u00";
      out += hex[c >> 4];
      out += hex[c & 0xf];
    } else if (c == 0xE2 && i + 2 < utf8.size() && static_cast<unsigned char>(utf8[i + 1]) == 0x80 &&
               (static_cast<unsigned char>(utf8[i + 2]) == 0xA8 || static_cast<unsigned char>(utf8[i + 2]) == 0xA9)) {
      out += static_cast<unsigned char>(utf8[i + 2]) == 0xA8 ? "\\u2028" : "\\u2029";
      i += 2;
    } else {
      out += static_cast<char>(c);
    }
  }
  out += '"';
  return out;
}

/// The script for a call from Dart ([method] and its JSON-string [args], plan C's channel): `set`, `patch`,
/// `theme`, `fit`, `select`. A missing argument or another method gives `""` (nothing to run).
inline std::string script(std::string_view method, const std::map<std::string, std::string> &args) {
  const auto arg = [&](const char *k) -> const std::string * {
    const auto it = args.find(k);
    return it == args.end() ? nullptr : &it->second;
  };
  const auto parse = [](const std::string &json) { return "JSON.parse(" + js_string(json) + ")"; };
  if (method == "set") {
    const auto scene = arg("scene"), opts = arg("opts");
    if (!scene || !opts) return "";
    return "rapp.set(" + parse(*scene) + ", " + parse(*opts) + ")";
  }
  if (method == "patch") {
    const auto p = arg("patch");
    return p ? "rapp.patch(" + parse(*p) + ")" : "";
  }
  if (method == "theme") {
    const auto t = arg("theme");
    return t ? "rapp.theme(" + parse(*t) + ")" : "";
  }
  if (method == "fit") return "rapp.fit()";
  if (method == "select") {
    const auto n = arg("node");
    return "rapp.select(" + (n ? js_string(*n) : std::string("null")) + ")";
  }
  return "";
}

/// "The person just tapped or dragged" (C18, DD5): the last time a press ended, kept for one second; and "a press is
/// going on" for `hold` (round-table spec section 13): one that began less than [kHoldMs] ago and has not ended. Times are
/// in milliseconds on any steady clock.
///
/// A hold taken from a press ([took_hold]) is told to Dart when that press ends: [up] or [lift_if_released] return
/// true, and the shell says `{"what":"up","x","y"}`; [cancel] returns true, and it says `{"what":"up","cancel":true}`.
/// A press that gave no hold says nothing when it ends.
struct Taps {
  /// How long after a press began a hold may still be taken from it.
  static constexpr int64_t kHoldMs = 5000;

  /// A press began (and has not ended yet).
  void down(int64_t ms) {
    held_ = true;
    hold_ = false;
    down_at_ = ms;
  }

  /// A press ended. True: a hold was taken from it, and the shell tells Dart where it was let go.
  bool up(int64_t ms) {
    const bool told = held_ && hold_;
    held_ = false;
    hold_ = false;
    lifted_ = true;
    at_ = ms;
    return told;
  }

  /// The system took the press away (a touch cancelled, a grab broken, the view gone): it is no tap. True: a hold was
  /// taken from it, and the shell tells Dart it was cancelled.
  bool cancel() {
    const bool told = held_ && hold_;
    held_ = false;
    hold_ = false;
    return told;
  }

  /// Return, Enter or Space pressed in the page: counts as a tap, and leaves a press going on (and its hold) alone.
  void key(int64_t ms) {
    lifted_ = true;
    at_ = ms;
  }

  /// Where the end of a press is not seen (Windows: the input is in WebView2's process): a press began and the
  /// button is no longer down ([button_down] false), so it ended about now. A press counts once. True as [up].
  bool lift_if_released(bool button_down, int64_t ms) { return held_ && !button_down ? up(ms) : false; }

  /// A press ended within the last second.
  bool just_now(int64_t ms) const { return lifted_ && ms - at_ < 1000; }

  /// A press is going on, began less than [kHoldMs] ago, and no hold was taken from it yet: `hold` may be.
  bool holding(int64_t ms) const { return held_ && !hold_ && ms >= down_at_ && ms - down_at_ < kHoldMs; }

  /// The shell acted on a `hold` during the press going on: one hold a press, and its end is told.
  void took_hold() {
    if (held_) hold_ = true;
  }

  /// A hold was taken from the press going on (its end is still to be told).
  bool hold_taken() const { return held_ && hold_; }

  /// A press is going on (began and not ended, as far as the shell has seen).
  bool pressed() const { return held_; }

 private:
  bool held_ = false, lifted_ = false, hold_ = false;
  int64_t at_ = 0, down_at_ = 0;
};

}  // namespace rapp::canvas
