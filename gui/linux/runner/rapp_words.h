#pragma once
// The words the Linux shell draws itself (menus, buttons, the file chooser, errors handed to Dart), in
// English, 中文 and 日本語 (i18n design §2.2). The language follows the app: Dart sends
// MethodChannel 'rapp/language' 'setLanguage' with 'en' / 'zh' / 'ja' (my_application.cc). Until it
// does, the system's first preferred language decides: zh… → 中文, ja… → 日本語, anything else →
// English. Japanese is a first draft: 待母语审.
//
// Header-only on purpose: gui/linux/tests/windows_smoke.cc includes rapp_windows.cc directly and
// scripts/test-linux-desktop.sh links no extra sources. No GTK here, so it builds and tests anywhere.
#include <cstddef>
#include <cstdlib>
#include <cstring>
#include <initializer_list>

namespace rapp {

enum class Lang { en, zh, ja };

// One entry per word; the order matches kWords below.
enum class Word {
  // Pixel window toolbar and its 「画质 / 剪贴板」 menu (rapp_windows.cc).
  presetLeast,
  presetSharpest,
  presetSmart,
  modeDuoGray,
  modeDuoColor,
  modeColor16,
  densitySaver,
  densityAdaptive,
  densityOriginal,
  moveTopLeft,
  remoteClipboard,
  clipInsert,
  clipCopyHere,
  putBack,
  copy,
  attach,
  qualityClipboard,
  cancelTransfer,
  send,
  retryFailed,
  // The file chooser and the errors handed to Dart (rapp_desktop.cc).
  chooserTitle,
  chooserAdd,
  cancel,
  errImage,
  errText,
  errFileList,
  errFilePath,
  errClipData,
  errClipWrite,
  count_,
};

struct Words {
  const char *en, *zh, *ja;
};

inline constexpr Words kWords[] = {
    {"Least data", "最省流", "最小データ"},
    {"Sharpest", "最清晰", "最高画質"},
    {"Smart", "智能", "スマート"},
    {"Two-tone · gray", "双色 · 灰度", "2色・グレー"},
    {"Two-tone · color", "双色 · 彩色", "2色・カラー"},
    {"Full color", "高彩", "フルカラー"},
    {"Data saver", "省流", "データ節約"},
    {"Adaptive", "自适应", "自動調整"},
    {"Original", "原画", "オリジナル"},
    {"Move the remote window to the top left", "把远端窗口移到左上角", "リモートのウィンドウを左上に移動"},
    {"Remote clipboard", "远端剪贴板", "リモートのクリップボード"},
    {"Insert into the writing panel", "插入到输入区", "入力パネルに挿入"},
    {"Copy to this device", "复制到本机", "このデバイスにコピー"},
    {"Put back in the main window", "放回主窗口", "メインウィンドウに戻す"},
    {"Copy", "复制", "コピー"},
    {"Attach", "附件", "添付"},
    {"Quality / Clipboard", "画质 / 剪贴板", "画質 / クリップボード"},
    {"Cancel transfer", "取消传输", "転送をキャンセル"},
    {"Send ⏎", "发送 ⏎", "送信 ⏎"},
    {"Retry what failed", "重试失败内容", "失敗した分を再送信"},
    {"Add attachments", "添加附件", "添付ファイルを追加"},
    {"Add", "添加", "追加"},
    {"Cancel", "取消", "キャンセル"},
    {"Couldn't read the image, or it's over 256 MB", "图片读取失败或超过 256 MB", "画像を読み込めないか、256 MB を超えています"},
    {"The text is over 256 MB", "文字超过 256 MB", "テキストが 256 MB を超えています"},
    {"The file list isn't valid", "文件列表无效", "ファイルの一覧が正しくありません"},
    {"A file path isn't valid", "文件路径无效", "ファイルのパスが正しくありません"},
    {"The clipboard data isn't valid", "剪贴板数据无效", "クリップボードのデータが正しくありません"},
    {"Couldn't write to the clipboard", "剪贴板写入失败", "クリップボードに書き込めませんでした"},
};
static_assert(sizeof(kWords) / sizeof(kWords[0]) == static_cast<std::size_t>(Word::count_),
              "one entry in kWords for every Word");

// A language tag to a language: zh… → zh, ja… → ja, anything else (en, fr, C, empty) → en.
inline Lang lang_of(const char *tag) {
  if (tag && std::strncmp(tag, "zh", 2) == 0) return Lang::zh;
  if (tag && std::strncmp(tag, "ja", 2) == 0) return Lang::ja;
  return Lang::en;
}

// The system's first preferred language, in the order gettext and g_get_language_names() read:
// LANGUAGE (a list; its first entry), LC_ALL, LC_MESSAGES, LANG. The first one set wins.
inline Lang system_lang() {
  for (const char *name : {"LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"}) {
    const char *value = std::getenv(name);
    if (value && *value) return lang_of(value);
  }
  return Lang::en;
}

inline Lang &current_lang() {
  static Lang lang = system_lang();
  return lang;
}

// From 'setLanguage': 'en', 'zh' or 'ja'. Anything else is refused and changes nothing.
inline bool set_language(const char *tag) {
  if (!tag) return false;
  if (std::strcmp(tag, "en") == 0) current_lang() = Lang::en;
  else if (std::strcmp(tag, "zh") == 0) current_lang() = Lang::zh;
  else if (std::strcmp(tag, "ja") == 0) current_lang() = Lang::ja;
  else return false;
  return true;
}

inline const char *word(Word w, Lang lang) {
  const Words &entry = kWords[static_cast<std::size_t>(w)];
  switch (lang) {
  case Lang::zh: return entry.zh;
  case Lang::ja: return entry.ja;
  case Lang::en: break;
  }
  return entry.en;
}

inline const char *word(Word w) { return word(w, current_lang()); }

} // namespace rapp
