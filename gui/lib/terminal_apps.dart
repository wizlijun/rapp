// The terminal apps rApp can only show as pixels, and the name they go by so they never read like a text terminal.

/// Bundle ids of the terminal apps the 终端 entry lists as 只能用画面看.
const terminalApps = {
  'com.apple.Terminal',
  'com.googlecode.iterm2',
  'com.mitchellh.ghostty',
  'com.github.wez.wezterm',
  'net.kovidgoyal.kitty',
  'org.alacritty',
  'dev.warp.Warp-Stable',
};

/// Marks a pixel terminal's name: Terminal reads 「终端（GUI）」, so plain 「终端」 is always the text terminal.
const guiSuffix = '（GUI）';

/// [name] as [app] is shown: a [terminalApps] app's name with [guiSuffix] (once), every other app's unchanged.
String guiAppName(String app, String name) =>
    terminalApps.contains(app) && !name.endsWith(guiSuffix) ? '$name$guiSuffix' : name;
