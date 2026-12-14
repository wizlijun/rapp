// The Windows and Linux canvas shells' shared rules (canvas plan D, Task 2): which navigations the page may make,
// which files it may load, the scripts that call it, and "just tapped". Built and run by scripts/test-canvas-rules.sh
// on the Mac and on Linux.
#include "canvas_rules.h"

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <string>

using namespace rapp::canvas;
namespace fs = std::filesystem;

static void require(bool ok, const std::string &what) {
  if (!ok) {
    std::fprintf(stderr, "FAIL %s\n", what.c_str());
    std::exit(1);
  }
}

static void decide_takes_only_open_and_place_right_after_a_tap() {
  const std::string open = "rapp-do:open?node=c2%2Fk%2Fitem%3A1";
  const std::string place = "rapp-do:place?node=c1&x=0&y=0&width=960&height=320";
  require(decide(open, true, true) == Nav::act, "open after a tap");
  require(decide(place, true, true) == Nav::act, "place after a tap");
  require(decide(open, true, false) == Nav::cancel, "open without a tap");
  require(decide(place, true, false) == Nav::cancel, "place without a tap");
  require(decide(kPage, true, true) == Nav::allow, "the page");
  require(decide(kPage, true, false) == Nav::allow, "the page without a tap");
  require(decide("rapp-do:open?node=a", false, true) == Nav::cancel, "not from a frame");
  require(decide(kPage, false, true) == Nav::cancel, "the page in a frame");
  require(action(open) == "open" && action(place) == "place", "action names");
  require(action("rapp-do:openx?node=a").empty(), "openx is no action");
}

static void decide_refuses_look_alikes() {
  require(decide("RAPP-DO:open?node=a", true, true) == Nav::act, "the scheme in another case");
  for (const char *url : {"rapp-do:open/../x?node=a", "rapp-do:openx?node=a", "rapp-do:run", "rapp-do:",
                          "rapp-do://open?node=a", "https://example.com", "rapp-app://canvas/index.html?x=1",
                          "rapp-app://canvas/index.html#a", "rapp-app://reader/index.html", "file:///etc/hosts",
                          "https://canvas/index.html", "rapp-app://canvas/index.htm", ""}) {
    require(decide(url, true, true) == Nav::cancel, std::string("look-alike ") + url);
  }
  require(decide("RAPP-APP://CANVAS/index.html", true, false) == Nav::allow, "the page's scheme and host in capitals");
  require(!is_page("rapp-app://canvas/INDEX.html"), "the path keeps its case");
}

static void write(const fs::path &p, const std::string &s) {
  std::ofstream f(p, std::ios::binary);
  f << s;
}

static void asset_paths_never_leave_the_folder() {
  const fs::path tmp = fs::temp_directory_path() / ("canvas-rules-" + std::to_string(std::rand()));
  const fs::path root = tmp / "canvas";
  fs::create_directories(root);
  write(root / "index.html", "<!doctype html>");
  write(root / "canvas.js", "1");
  write(tmp / "secret", "no");
  fs::create_directory_symlink(root, tmp / "link-root");
  fs::create_symlink("../secret", root / "out");

  const auto js = file("rapp-app://canvas/canvas.js?v=1", root);
  require(js && fs::equivalent(*js, root / "canvas.js"), "canvas.js is served");
  require(file("RAPP-APP://CANVAS/index.html#x", root).has_value(), "index.html, scheme in capitals, fragment dropped");
  require(asset("rapp-app://canvas/canvas.js?v=1") == std::optional<std::string>("canvas.js"), "asset path");
  for (const char *url : {"rapp-app://reader/canvas.js", "rapp-app://canvas/../secret", "rapp-app://canvas/%2e%2e/secret",
                          "rapp-app://canvas/a\\..\\..\\secret", "rapp-app://canvas//canvas.js", "rapp-app://canvas/./canvas.js",
                          "rapp-app://canvas/out", "rapp-app://canvas/none.js", "rapp-app://canvas/", "rapp-app://canvas",
                          "file:///etc/hosts"}) {
    require(!file(url, root).has_value(), std::string("refused ") + url);
  }
  require(!asset(std::string("rapp-app://canvas/a\0b", 21)).has_value(), "a NUL");
  require(file("rapp-app://canvas/canvas.js", tmp / "link-root").has_value(), "a root reached through a link");

  require(std::string(mime("a/index.html")) == "text/html; charset=utf-8", "html");
  require(std::string(mime("canvas.js")) == "text/javascript; charset=utf-8", "js");
  require(std::string(mime("canvas.css")) == "text/css; charset=utf-8", "css");
  require(std::string(mime("x.bin")) == "application/octet-stream", "other");
  require(std::string(mime(fs::u8path("\xE7\x94\xBB\xE5\xB8\x83.html"))) == "text/html; charset=utf-8", "a non-ASCII name");
  require(std::string(mime(fs::u8path("a.\xE7\x94\xBB"))) == "application/octet-stream", "a non-ASCII extension");
  fs::remove_all(tmp);
}

static void script_strings_survive_quotes_line_separators_and_emoji() {
  // {"t":"a"b\c<newline></script><U+2028>😀中"}
  const std::string in = "{\"t\":\"a\"b\\c\n</script>\xE2\x80\xA8\xF0\x9F\x98\x80\xE4\xB8\xAD\"}";
  const std::string out = js_string(in);
  require(out.front() == '"' && out.back() == '"', "quoted");
  require(out.find('\n') == std::string::npos, "no bare newline");
  require(out.find("\xE2\x80\xA8") == std::string::npos, "no bare U+2028");
  require(out.find("\\u000a") != std::string::npos, "newline written as \\u000a");
  require(out.find("\\u2028") != std::string::npos, "U+2028 written as \\u2028");
  require(out.find("\\\"t\\\"") != std::string::npos, "quotes escaped");
  require(out.find("b\\\\c") != std::string::npos, "backslash escaped");
  require(out.find("</script>") != std::string::npos, "</script> as it is");
  require(out.find("\xF0\x9F\x98\x80\xE4\xB8\xAD") != std::string::npos, "emoji and Chinese as they are");
  require(js_string("\xE2\x80\xA9") == "\"\\u2029\"", "U+2029");
  require(js_string(std::string("\x01", 1)) == "\"\\u0001\"", "a control byte");

  require(script("set", {{"scene", "{}"}, {"opts", "{}"}}) == "rapp.set(JSON.parse(\"{}\"), JSON.parse(\"{}\"))", "set");
  require(script("patch", {{"patch", "{\"a\":1}"}}) == "rapp.patch(JSON.parse(\"{\\\"a\\\":1}\"))", "patch");
  require(script("theme", {{"theme", "{}"}}) == "rapp.theme(JSON.parse(\"{}\"))", "theme");
  require(script("fit", {}) == "rapp.fit()", "fit");
  require(script("select", {}) == "rapp.select(null)", "select none");
  require(script("select", {{"node", "c1"}}) == "rapp.select(\"c1\")", "select one");
  require(script("run", {}).empty(), "no other method");
  require(script("set", {{"scene", "{}"}}).empty(), "set needs opts");
  require(script("patch", {}).empty() && script("theme", {}).empty(), "patch and theme need theirs");
}

static void taps_last_one_second() {
  Taps t;
  require(!t.just_now(0), "nothing yet");
  t.up(1000);
  require(t.just_now(1999), "within a second");
  require(!t.just_now(2000), "a second later");
  Taps d;
  d.down(0);
  d.lift_if_released(true, 30000);
  require(!d.just_now(30000), "still held");
  d.lift_if_released(false, 30010);
  require(d.just_now(30500), "released");
  d.lift_if_released(false, 30600);
  require(d.just_now(31009) && !d.just_now(31010), "one press lifts once");
}

int main() {
  decide_takes_only_open_and_place_right_after_a_tap();
  decide_refuses_look_alikes();
  asset_paths_never_leave_the_folder();
  script_strings_survive_quotes_line_separators_and_emoji();
  taps_last_one_second();
  std::puts("PASS canvas rules");
  return 0;
}
