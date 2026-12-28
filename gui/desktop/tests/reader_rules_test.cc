// The rules of the reader on Windows (SF-261228-01; gui/desktop/reader_rules.h): where its navigations may go, which
// files it may load, its scripts, and how WebView2's answers are read. Built and run by scripts/test-canvas-rules.sh on
// the Mac and on Linux.
#include "reader_rules.h"

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <string>

using namespace rapp::reader;
namespace fs = std::filesystem;

static void require(bool ok, const std::string &what) {
  if (!ok) {
    std::fprintf(stderr, "FAIL %s\n", what.c_str());
    std::exit(1);
  }
}

static void the_page_loads_and_links_wait_for_a_click() {
  require(decide(kPage, true, false) == Nav::allow, "the page");
  require(decide("RAPP-APP://reader/index.html", true, false) == Nav::allow, "the scheme in another case");
  require(decide("rapp-app://reader/index.html#4-\xe6\x95\xb0\xe5\xad\xa6\xe5\x85\xac\xe5\xbc\x8f", true, false) == Nav::allow, "the page at a heading");
  require(decide(kPage, false, true) == Nav::cancel, "not in a frame");
  require(decide("https://example.com/a", true, true) == Nav::web, "an address after a click");
  require(decide("http://example.com/a", true, false) == Nav::cancel, "an address by a script");
  std::string rel;
  require(decide("rapp-copy://page/sub/%E5%9B%BE.md#x", true, true, &rel) == Nav::open && rel == "sub/%E5%9B%BE.md",
          "a file of the directory, as written");
  require(decide("rapp-copy://page/b.md", true, false) == Nav::cancel, "a file without a click");
  for (const char *url : {"rapp-app://reader/index.html?x=1", "rapp-app://reader/index2.html", "rapp-app://canvas/index.html",
                          "rapp-do:open?node=a", "file:///C:/Windows/win.ini", "rapp-copy://page/", "rapp-copy://page/%2E%2E/x.md",
                          "rapp-copy://page/../x.md", "javascript:alert(1)", "data:text/html,x", "about:blank"}) {
    require(decide(url, true, true) == Nav::cancel, std::string("refused: ") + url);
  }
}

static void paths_never_go_up() {
  require(asset("rapp-app://reader/reader.js") == std::optional<std::string>("reader.js"), "the script");
  require(asset("rapp-app://reader/fonts/KaTeX_Main-Regular.woff2?v=1") == std::optional<std::string>("fonts/KaTeX_Main-Regular.woff2"),
          "a font, without its query");
  for (const char *url : {"rapp-app://reader/", "rapp-app://reader/../x", "rapp-app://reader/a//b", "rapp-app://reader/%2e%2e/x",
                          "rapp-app://reader/a\\b", "rapp-app://canvas/canvas.js"}) {
    require(!asset(url), std::string("no asset: ") + url);
  }
  require(copy_path("rapp-copy://page/%E5%9B%BE.svg") == std::optional<std::string>("\xE5\x9B\xBE.svg"), "escapes undone");
  require(copy_path("rapp-copy://page/100%.png") == std::optional<std::string>("100%.png"), "a stray % is the name's");
  for (const char *url : {"rapp-copy://page/%2E%2E/secret.png", "rapp-copy://page/a/%2e%2e/%2e%2e/x.png", "rapp-copy://page/a%5Cb.png",
                          "rapp-copy://page/a%00.png", "rapp-copy://other/x.png", "rapp-copy://page/C:/Users/x/a.png",
                          "rapp-copy://page/C%3A/Users/x/a.png", "rapp-copy://page/a.png%3Azone"}) {
    require(!copy_path(url), std::string("no path: ") + url);
  }
}

static void only_pictures_of_the_directory() {
  const auto root = fs::temp_directory_path() / "rapp-reader-rules";
  fs::remove_all(root);
  fs::create_directories(root / "doc" / "sub");
  fs::create_directories(root / "pages" / "fonts");
  std::ofstream(root / "doc" / "a.png") << "png";
  std::ofstream(root / "doc" / "sub" / "B.SVG") << "<svg/>";
  std::ofstream(root / "doc" / "notes.md") << "# x";
  std::ofstream(root / "secret.png") << "no";
  std::ofstream(root / "pages" / "reader.js") << "js";
  const auto dir = root / "doc";
  require(picture("rapp-copy://page/a.png", dir).has_value(), "a picture beside it");
  require(picture("rapp-copy://page/sub/B.SVG", dir).has_value(), "a picture below it, the extension in capitals");
  require(!picture("rapp-copy://page/notes.md", dir), "not a document");
  require(!picture("rapp-copy://page/%2E%2E/secret.png", dir), "not above it");
  require(!picture("rapp-copy://page/sub", dir), "not a folder");
  require(!picture("rapp-copy://page/none.png", dir), "not what is not there");
  require(page_file("rapp-app://reader/reader.js", root / "pages").has_value(), "the reader's own file");
  require(!page_file("rapp-app://reader/fonts", root / "pages"), "not its folder");
  require(!picture("rapp-copy://page/a.png", fs::path()), "no directory: nothing at all");
  require(!page_file("rapp-app://reader/reader.js", fs::path()), "no root: nothing at all");
  require(!picture("rapp-copy://page/a.png", dir / "a.png"), "a file is no directory");
  require(std::string(mime(root / "A.Png")) == "image/png" && std::string(mime(root / "b.Svg")) == "image/svg+xml", "types in any case");
  require(std::string(mime(root / "doc" / "a.png")) == "image/png" && std::string(mime(root / "x.svg")) == "image/svg+xml" &&
              std::string(mime(root / "f.woff2")) == "font/woff2" && std::string(mime(root / "reader.js")).rfind("text/javascript", 0) == 0,
          "types");
  fs::remove_all(root);
}

static void scripts_carry_json_as_strings() {
  require(show("{\"a\":1}", "{}") == "rapp.show(JSON.parse(\"{\\\"a\\\":1}\"), \"rapp-copy://page/\", JSON.parse(\"{}\"))", "show");
  require(panel("") == "rapp.panel(null)" && panel("outline") == "rapp.panel(\"outline\")", "panel");
  require(update("{}", "{}").find("return 0") != std::string::npos, "update says when it could not");
  require(go_to("k\"1") == "rapp.goTo(\"k\\\"1\") === true", "goTo");
  require(section(true) == "JSON.stringify(rapp.section(true))", "section");
  require(compare("{}", "{}").find("rapp.compare(c.parts, c.who, c.words") != std::string::npos, "compare");
}

static void answers_are_read() {
  require(json_string("\"a\\\"b\\\\c\\n\"") == std::optional<std::string>("a\"b\\c\n"), "escapes");
  require(json_string("\"\\u56fe\\ud83d\\ude00\"") == std::optional<std::string>("\xE5\x9B\xBE\xF0\x9F\x98\x80"), "escaped characters and a pair");
  require(json_string("null") == std::nullopt && json_string("true") == std::nullopt && json_string("\"a") == std::nullopt, "no string");
  require(picked("\"{\\\"quote\\\":\\\"x\\\"}\"") == "{\"quote\":\"x\"}", "picked");
  require(picked("\"null\"") == "null" && picked("null") == "null", "nothing picked");
  require(picked("\"{" + std::string(50 * 1024, 'x') + "\"") == "null", "too much");
}

int main() {
  the_page_loads_and_links_wait_for_a_click();
  paths_never_go_up();
  only_pictures_of_the_directory();
  scripts_carry_json_as_strings();
  answers_are_read();
  std::puts("reader_rules: ok");
  return 0;
}
