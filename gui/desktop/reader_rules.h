// The rules of the reader on Windows (SF-261228-01; gui/windows/runner/reader_channel.cpp): where its navigations may go,
// which files it may load, the scripts that give it what Dart says, and how WebView2's answer to a script is read. The
// same rules as macOS's ReaderNav, ReaderPages and ReaderPictures (gui/macos/Runner/ReaderPlugin.swift) and iOS's
// WebPreview.decide for the reader. C++17 and the standard library only, so it builds and is tested on the Mac too
// (scripts/test-canvas-rules.sh).
#pragma once

#include <algorithm>
#include <cstdint>
#include <filesystem>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <system_error>

#include "canvas_rules.h"

namespace rapp::reader {

/// The reader page's address, and the base its document's pictures and links are under (the document's directory).
inline constexpr const char *kPage = "rapp-app://reader/index.html";
inline constexpr const char *kBase = "rapp-copy://page/";

enum class Nav { allow, cancel, web, open };

/// [url] is the reader page itself: scheme and host in any case, the path as it is, no query; with a #fragment or not
/// (the page goes to a heading by one, and is loaded again with it after its process ended), as on the Mac.
inline bool is_page(std::string_view url) {
  constexpr std::string_view head = "rapp-app://reader/";
  const std::string_view page = kPage;
  url = url.substr(0, url.find('#'));
  return url.size() == page.size() && canvas::detail::starts_ci(url, head) && url.substr(head.size()) == page.substr(head.size());
}

namespace detail {

inline int hex(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return -1;
}

/// [path] split at `/`: none of its segments empty, `.` or `..`, and no backslash, colon (a drive, a stream) or NUL in
/// it.
inline bool plain(std::string_view path) {
  if (path.empty() || path.find_first_of(std::string_view("\\:\0", 3)) != std::string_view::npos) return false;
  size_t start = 0;
  while (true) {
    const auto slash = path.find('/', start);
    const auto seg = path.substr(start, slash == std::string_view::npos ? std::string_view::npos : slash - start);
    if (seg == "." || seg == ".." || (seg.empty() && slash != std::string_view::npos)) return false;
    if (slash == std::string_view::npos) return !seg.empty();
    start = slash + 1;
  }
}

}  // namespace detail

/// [s] with its %XX escapes undone; a % that begins no escape is one of the name's, as on the Mac.
inline std::string unescape(std::string_view s) {
  std::string out;
  out.reserve(s.size());
  for (size_t i = 0; i < s.size(); ++i) {
    if (s[i] == '%' && i + 2 < s.size() && detail::hex(s[i + 1]) >= 0 && detail::hex(s[i + 2]) >= 0) {
      out += static_cast<char>(detail::hex(s[i + 1]) * 16 + detail::hex(s[i + 2]));
      i += 2;
    } else {
      out += s[i];
    }
  }
  return out;
}

/// The part of [url] after [head] (in any case) up to a query or fragment; nullopt when it does not begin so.
inline std::optional<std::string_view> after(std::string_view url, std::string_view head) {
  if (!canvas::detail::starts_ci(url, head)) return std::nullopt;
  auto rest = url.substr(head.size());
  return rest.substr(0, std::min(rest.find('?'), rest.find('#')));
}

/// The path under the reader's folder that [url] asks for (`rapp-app://reader/...`), as it is written; nullopt for
/// anything else, or one with an escape, `.` or `..`.
inline std::optional<std::string> asset(std::string_view url) {
  const auto rest = after(url, "rapp-app://reader/");
  if (!rest || rest->find('%') != std::string_view::npos || !detail::plain(*rest)) return std::nullopt;
  return std::string(*rest);
}

/// The path in the document's directory that [url] means (`rapp-copy://page/...`), escapes undone: UTF-8, from the
/// directory down; nullopt for anything else, or one that goes up (`..`, also when hidden in an escape).
inline std::optional<std::string> copy_path(std::string_view url) {
  const auto rest = after(url, kBase);
  if (!rest) return std::nullopt;
  const auto path = unescape(*rest);
  if (!detail::plain(path)) return std::nullopt;
  return path;
}

/// [p] resolved, when it is a regular file under [root] (resolved too).
/// None for an empty [root], or one that is no folder: else every file would be under it.
inline std::optional<std::filesystem::path> under(const std::filesystem::path &root, const std::filesystem::path &p) {
  namespace fs = std::filesystem;
  if (root.empty()) return std::nullopt;
  std::error_code ec;
  auto base = fs::weakly_canonical(root, ec);
  if (ec || base.empty() || !fs::is_directory(base, ec) || ec) return std::nullopt;
  if (base.filename().empty()) base = base.parent_path();
  const auto file = fs::weakly_canonical(p, ec);
  if (ec) return std::nullopt;
  if (std::mismatch(base.begin(), base.end(), file.begin(), file.end()).first != base.end() || file == base) return std::nullopt;
  if (!fs::is_regular_file(file, ec) || ec) return std::nullopt;
  return file;
}

/// The reader's own file that [url] asks for, under [root] (gui/assets/pages/reader as Flutter ships it).
inline std::optional<std::filesystem::path> page_file(std::string_view url, const std::filesystem::path &root) {
  const auto rel = asset(url);
  if (!rel) return std::nullopt;
  return under(root, root / std::filesystem::u8path(*rel));
}

/// Whether [p] is a picture the reader shows, by its extension in any case.
inline bool is_picture(const std::filesystem::path &p) {
  static const std::set<std::string> kinds = {".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg"};
  auto ext = p.extension().u8string();
  std::string lower(ext.begin(), ext.end());
  for (auto &c : lower) c = canvas::detail::lower(c);
  return kinds.count(lower) > 0;
}

/// The picture [url] (`rapp-copy://page/...`) means in the document's directory [dir] or below it: nothing else of it is read.
inline std::optional<std::filesystem::path> picture(std::string_view url, const std::filesystem::path &dir) {
  const auto rel = copy_path(url);
  if (!rel) return std::nullopt;
  const auto file = under(dir, dir / std::filesystem::u8path(*rel));
  if (!file || !is_picture(*file)) return std::nullopt;
  return file;
}

/// The content type of a file the reader is given; the extension in any case.
inline const char *mime(const std::filesystem::path &p) {
  const auto u8 = p.extension().u8string();
  std::string ext(u8.begin(), u8.end());
  for (auto &c : ext) c = canvas::detail::lower(c);
  if (ext == ".woff2") return "font/woff2";
  if (ext == ".png") return "image/png";
  if (ext == ".jpg" || ext == ".jpeg") return "image/jpeg";
  if (ext == ".gif") return "image/gif";
  if (ext == ".webp") return "image/webp";
  if (ext == ".bmp") return "image/bmp";
  if (ext == ".svg") return "image/svg+xml";
  if (ext == ".html") return "text/html; charset=utf-8";
  if (ext == ".js") return "text/javascript; charset=utf-8";
  if (ext == ".css") return "text/css; charset=utf-8";
  return "application/octet-stream";
}

/// What becomes of a navigation of the reader to [url]: frames go nowhere; the page loads; an address goes to the app
/// (the system's browser) and another file of the directory to the app, only right after the person clicked or pressed
/// a key ([tapped]); everything else is cancelled. [rel] gets that file's path from the directory, as in the URL.
inline Nav decide(std::string_view url, bool main_frame, bool tapped, std::string *rel = nullptr) {
  if (!main_frame) return Nav::cancel;
  if (is_page(url)) return Nav::allow;
  if (canvas::detail::starts_ci(url, "https://") || canvas::detail::starts_ci(url, "http://")) {
    return tapped ? Nav::web : Nav::cancel;
  }
  if (const auto rest = after(url, kBase)) {
    if (!tapped || !copy_path(url)) return Nav::cancel;
    if (rel) *rel = std::string(*rest);
    return Nav::open;
  }
  return Nav::cancel;
}

/// `rapp.show` of [doc] in the colours [theme] (both JSON), its pictures under [kBase].
inline std::string show(const std::string &doc, const std::string &theme) {
  using canvas::js_string;
  return "rapp.show(JSON.parse(" + js_string(doc) + "), " + js_string(kBase) + ", JSON.parse(" + js_string(theme) + "))";
}

/// `rapp.compare` of [compare] (JSON `{parts, who, words}`) in the colours [theme].
inline std::string compare(const std::string &compare, const std::string &theme) {
  using canvas::js_string;
  return "(() => { const c = JSON.parse(" + js_string(compare) + "); rapp.compare(c.parts, c.who, c.words, JSON.parse(" +
         js_string(theme) + "), " + js_string(kBase) + ") })()";
}

/// `rapp.update`, answered 1 when the page took it and 0 when it could not (Dart then shows the document its own way).
inline std::string update(const std::string &doc, const std::string &words) {
  using canvas::js_string;
  return "(() => { try { rapp.update(JSON.parse(" + js_string(doc) + "), JSON.parse(" + js_string(words) +
         ")); return 1 } catch (e) { return 0 } })()";
}

inline std::string beside(const std::string &state) { return "rapp.beside(JSON.parse(" + canvas::js_string(state) + "))"; }

/// [panel] empty: none (closes either).
inline std::string panel(const std::string &panel) {
  return "rapp.panel(" + (panel.empty() ? std::string("null") : canvas::js_string(panel)) + ")";
}

inline std::string notes(const std::string &notes, const std::string &words) {
  return "rapp.notes(JSON.parse(" + canvas::js_string(notes) + "), JSON.parse(" + canvas::js_string(words) + "))";
}

inline std::string go_to(const std::string &key) { return "rapp.goTo(" + canvas::js_string(key) + ") === true"; }

inline std::string section(bool whole) { return std::string("JSON.stringify(rapp.section(") + (whole ? "true" : "false") + "))"; }

inline constexpr const char *kPicked = "JSON.stringify(rapp.picked())";

/// What WebView2 answers a script with (the result as JSON) when that is a string: the string; nullopt for anything else.
inline std::optional<std::string> json_string(std::string_view json) {
  if (json.size() < 2 || json.front() != '"' || json.back() != '"') return std::nullopt;
  std::string out;
  auto put = [&out](uint32_t c) {
    if (c < 0x80) {
      out += static_cast<char>(c);
    } else if (c < 0x800) {
      out += static_cast<char>(0xC0 | (c >> 6));
      out += static_cast<char>(0x80 | (c & 0x3F));
    } else if (c < 0x10000) {
      out += static_cast<char>(0xE0 | (c >> 12));
      out += static_cast<char>(0x80 | ((c >> 6) & 0x3F));
      out += static_cast<char>(0x80 | (c & 0x3F));
    } else {
      out += static_cast<char>(0xF0 | (c >> 18));
      out += static_cast<char>(0x80 | ((c >> 12) & 0x3F));
      out += static_cast<char>(0x80 | ((c >> 6) & 0x3F));
      out += static_cast<char>(0x80 | (c & 0x3F));
    }
  };
  auto four = [&json](size_t at, uint32_t *v) {
    if (at + 4 > json.size() - 1) return false;
    uint32_t n = 0;
    for (size_t k = 0; k < 4; ++k) {
      const int h = detail::hex(json[at + k]);
      if (h < 0) return false;
      n = n * 16 + static_cast<uint32_t>(h);
    }
    *v = n;
    return true;
  };
  for (size_t i = 1; i + 1 < json.size(); ++i) {
    const char c = json[i];
    if (c == '"') return std::nullopt;
    if (c != '\\') {
      out += c;
      continue;
    }
    if (++i + 1 > json.size() - 1) return std::nullopt;
    switch (json[i]) {
      case '"': out += '"'; break;
      case '\\': out += '\\'; break;
      case '/': out += '/'; break;
      case 'b': out += '\b'; break;
      case 'f': out += '\f'; break;
      case 'n': out += '\n'; break;
      case 'r': out += '\r'; break;
      case 't': out += '\t'; break;
      case 'u': {
        uint32_t v = 0;
        if (!four(i + 1, &v)) return std::nullopt;
        i += 4;
        if (v >= 0xD800 && v < 0xDC00) {
          uint32_t low = 0;
          if (i + 2 < json.size() && json[i + 1] == '\\' && json[i + 2] == 'u' && four(i + 3, &low) && low >= 0xDC00 && low < 0xE000) {
            v = 0x10000 + ((v - 0xD800) << 10) + (low - 0xDC00);
            i += 6;
          } else {
            v = 0xFFFD;
          }
        } else if (v >= 0xDC00 && v < 0xE000) {
          v = 0xFFFD;
        }
        put(v);
        break;
      }
      default: return std::nullopt;
    }
  }
  return out;
}

/// What the page says is selected (`rapp.picked`, as WebView2 answers it), when it is a string of no more than 48 KB;
/// else `null`, which Dart reads as nothing picked.
inline std::string picked(std::string_view answer) {
  const auto s = json_string(answer);
  return s && s->size() <= 48 * 1024 && !s->empty() && s->front() == '{' ? *s : std::string("null");
}

}  // namespace rapp::reader
