#!/usr/bin/env bash
# Build an Omarchy/Arch x86_64 package and a portable bundle for the same release.
set -euo pipefail
cd "$(dirname "$0")/.."
repo_root=$PWD
package_revision=${PKGREL-1}
[[ $package_revision =~ ^[1-9][0-9]*$ ]] || { echo 'PKGREL must be a positive integer.' >&2; exit 1; }
# Keep release asset names compatible with LinuxUpdate. Revised portable archives
# have the same name, so put revisions in separate directories rather than overwrite.
default_dist="$repo_root/dist"
if [[ $package_revision != 1 ]]; then
  default_dist="$default_dist/pkgrel-$package_revision"
fi
dist_dir=${DIST_DIR:-$default_dist}
[[ $(uname -m) == x86_64 ]] || { echo 'This package targets x86_64.' >&2; exit 1; }
for tool in python3 makepkg fakeroot zstd tar; do
  command -v "$tool" >/dev/null || { echo "Missing build tool: $tool" >&2; exit 1; }
done
[[ -z $(git status --porcelain) ]] || { echo 'Commit source changes before packaging.' >&2; exit 1; }
version=$(python3 - <<'PY'
import tomllib
from pathlib import Path
print(tomllib.loads(Path('rust/Cargo.toml').read_text())['workspace']['package']['version'])
PY
)
name="rapp-$version-omarchy-x86_64"
package="rapp-omarchy-$version-$package_revision-x86_64.pkg.tar.zst"
checksums="$name-SHA256SUMS"
mkdir -p "$dist_dir"
dist_dir=$(cd "$dist_dir" && pwd -P)
for artifact in "$name.tar.gz" "$package" "$checksums"; do
  [[ ! -e "$dist_dir/$artifact" && ! -L "$dist_dir/$artifact" ]] || { echo "Already exists: $dist_dir/$artifact" >&2; exit 1; }
done
# The round table's window (linux-parity #7): RAPP_ROUNDTABLE_DIR names the round table's public Linux build, checked
# before the long build. With it, WebKitGTK and GStreamer's audio are dependencies (the window and its Web Audio).
# shellcheck source=lib/roundtable-linux.sh
. scripts/lib/roundtable-linux.sh
rt_dir=${RAPP_ROUNDTABLE_DIR:-}
rt_depends=
rt_optdepends="'webkit2gtk-4.1: 项目画布'"
if [[ -n $rt_dir ]]; then
  rt_version=$(roundtable_dir_check "$rt_dir") || exit 1
  rt_depends=" 'webkit2gtk-4.1' 'gst-plugins-base' 'gst-plugins-good'"
  rt_optdepends="'gst-libav: 圆桌电视放 H.264 视频'"
  echo "== round table window: $rt_version ($rt_dir)"
else
  echo '!! no round table window (RAPP_ROUNDTABLE_DIR unset): the package carries none'
fi
./scripts/build-linux.sh
# macOS builds may commit gui/pubspec.lock from an older Flutter SDK, while Linux requires Flutter >= 3.50.0 whose
# SDK pins re-resolve transitive packages in pubspec.lock during `flutter build linux`. Line 19 already verified a
# clean tree before building; restore pubspec.lock alone and still reject any CMake or source migration.
git checkout -- gui/pubspec.lock
# Flutter may migrate files for a different SDK. Do not mislabel such a build.
[[ -z $(git status --porcelain) ]] || { echo 'Build modified source files; review and commit before packaging.' >&2; exit 1; }
work=$(mktemp -d "$dist_dir/.linux-package.XXXXXX")
trap 'rm -rf "$work"' EXIT
stage="$work/$name"
mkdir -p "$stage"
cp -a gui/build/linux/x64/release/bundle/. "$stage/"
if [[ -n $rt_dir ]]; then
  mkdir -p "$stage/roundtable"
  cp -a "$rt_dir/." "$stage/roundtable/"
fi
cp gui/macos/Runner/Assets.xcassets/AppIcon.appiconset/app_icon_256.png "$stage/rapp.png"
cp scripts/linux/rapp.desktop "$stage/rapp.desktop"
cp LICENSE "$stage/LICENSE"
cp -a rust/speech-linux/licenses "$stage/speech-licenses"
cp -a rust/host-linux/licenses "$stage/host-licenses"
python3 - "$stage" <<'PY'
import hashlib, json, platform, subprocess, sys
from pathlib import Path
stage=Path(sys.argv[1])
commit=subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip()
info={'source_commit':commit,'source_url':f'https://github.com/wizlijun/rapp/tree/{commit}',
      'platform':'Omarchy / Arch Linux x86_64','architecture':platform.machine(),
      'flutter':json.loads((stage/'FLUTTER-INFO.json').read_text()),
      'flutter_engine_sha256':hashlib.sha256((stage/'lib/libflutter_linux_gtk.so').read_bytes()).hexdigest(),
      'rust':subprocess.check_output(['rustc','--version'],text=True).strip(),
      'runtime_packages':subprocess.check_output(['pacman','-Q','glibc','gtk3','gtk4','at-spi2-core','libxkbcommon','libayatana-appindicator'],text=True).splitlines()}
(stage/'BUILD-INFO.json').write_text(json.dumps(info,ensure_ascii=False,indent=2)+'\n')
(stage/'README-LINUX.txt').write_text('''rApp for Omarchy / Arch Linux x86_64 (SSE4.2 CPU required for local speech)

Recommended installation: download the matching .pkg.tar.zst release asset, then:
  sudo pacman -U ./rapp-omarchy-*.pkg.tar.zst
Open rApp from the application launcher or run `rapp`.
Remove the installed package with `sudo pacman -R rapp-omarchy`.

Portable bundle:
  sudo pacman -S --needed gtk3 gtk4 at-spi2-core libxkbcommon libayatana-appindicator xdg-utils libpulse webkit2gtk-4.1
  项目画布要用 WebKitGTK；没装时 rApp 照常能用，只有画布打不开。
  Previews of this computer's pictures and videos (on your phone) need ffmpeg:
  sudo pacman -S --needed ffmpeg
  圆桌骑士 (Round table knights) comes in packages built with the round table
  (RAPP_ROUNDTABLE_DIR); it needs webkit2gtk-4.1, gst-plugins-base and gst-plugins-good,
  and gst-libav for the TV's videos. Open it from 需要你 or with Ctrl+Alt+Shift+K.
  On Hyprland, to float it: windowrule = float, class:^(rapp-roundtable)$
  ./rapp
Keep the entire directory together (lib/, data/, and the worker executables).
Requires glibc >= 2.39, GTK4 >= 4.12, and a graphical Wayland or X11 session.
This build targets current Omarchy/Arch; it is not a generic all-distributions binary.

Hold the voice button or Right Alt to dictate. First use downloads a verified
142 MB Whisper base model to ~/.cache/rapp/speech (or XDG_CACHE_HOME).
Recordings can last up to five minutes. After release, capture stops immediately;
local recognition can take up to five minutes to finish on slower CPUs.
Recognition runs locally; Chinese is preferred when present in the system
language list (including LANGUAGE), otherwise the first language is used.
Audio stays in memory and is never saved or uploaded. Requires a PulseAudio-compatible server and libpulse.
Esc cancels; Tab edits before sending. Change the shortcut in the sidebar.
AI correction learning and prompt/chat modes use the shared LLM endpoint.
Gateway hotwords provide spelling context to local recognition on each recording.
Cached correction rules fix recognized words locally before sending or editing.
The input dock (with a full-top-edge drag handle and 1/3-width grip bar), corner
quick-area toggle (staying beside 收起/输入 and 语音 whether the writing panel is
open or closed), customizable key bar (default first row `Tab Esc ⌃C ⌫ ⏎ ↑ ⋯`,
editable in the sidebar `键盘布局` page; 17 px thick-line drawn Enter and arrow icons,
platform UI key-face fonts, `Ctrl` label, 3-character minimum phrase-chip width,
second row `⌘C ⌘V ⌘T ⌘ Ctrl PgUp PgDn ← ↓ →` with inverted-T arrows aligning `↓`
under `↑` and `→` under `⋯`, terminal `PgUp`/`PgDn` history paging or alt-screen
keys, terminal `⌘T`, sticky `⌘` + letter rApp shortcuts, and automatic `Ctrl`/`⌘`
release when `⋯` folds), redesigned quick-area first row (starred items or
30-day usage-ranked items in front, pinned `命令▾` and `常用语▾` menus on the
right whose refused items explain why inside the menu only, dedicated sidebar
`常用语`, `命令`, and `键盘布局` pages, and 7 built-in AI tool commands 新对话 /
切模式 / 换模型 / 压缩 / 恢复 / 用量 / 搜历史 for Claude Code, Codex, Gemini CLI,
agy and opencode, stored in `quick.json` with one-time migration from `0.15.63`/`64`
key actions without overwriting unreadable unmovable files or newer-version schemas,
and synced across devices via `rapp-center` `/prefs/v1/…` while dropping closed links
on pause or reconnect), overview Open App
dropdown menu (labeling pixel terminals as `名字（GUI）` so plain `终端` always
refers to the text terminal), overview Local column `终端` card (live local `rapp-term` list with
one-click `新建`, auto-expanding the Local column while terminals run; rows are
display-only on Linux), overview Local column inbound sessions, per-device `不锁屏`
switch in the middle of each computer's `桌面` card with long-press/hover status details
(holding Hyprland/Omarchy awake via `systemd-inhibit --what=idle:sleep`, skipping
auto-lock, and marking the folded Local strip while active), 256 KiB hub load-history
replies without dropping links,
OSC 7501 program status, `rapp emit` + `RAPP_TERM` status events, GUI app state rules client support, top-bar status queue, Needs You
direct jump, OSC 0/1/2 terminal titles (with · 2 numbering on clashes),
multi-terminal Ctrl+Shift+T / Ctrl+Shift+W / End Terminal / clean exit /
host `<dir> · <prog>` window titles, foreground-program terminal titles with
CLI subtitle, single-flight New Terminal, unified SessionBlock / FavoriteBlock
cards across the overview, top-bar session list and side-panel Sessions tab,
host-persisted session labels (custom title and note on session cards, standby
and stopped-terminal cards with one-tap restart carrying the label, and Local
column label management), overview device OS marks using official brand shapes
(detecting Omarchy via `/usr/share/omarchy/shell` vs Linux), favorite
Terminal restore/creation, text terminal restore (pre-boot 常用 · 终端 恢复,
Devices-tab saved-terminal recovery, zsh/bash/fish OSC 7502 shell hooks with
venv/conda reactivation and non-executing command prefill, secret-line filtering,
and 新建 / Ctrl+Shift+T starting in the current or last terminal's directory),
device headroom/load bars with 1-hour detail sparklines and Needs You resource
warnings, companion center service (`rapp-center`, migrating `local/state/` to
`local/center/` and `services.json` `state` to `center`), event outbox and cross-device
StateSync / StateOut status queue, Needs You `推断` inferred waits, `别处开着`
open-elsewhere session cards (`/v1/watch`, `/v1/seen`, `/v1/desk/<fp>`, `/v1/routes`,
`/state/v1/…`, `/prefs/v1/…`, 中心服务 settings, per-device `SetService` switches, and overview
本机 `连上的服务` status rows for 中心服务 and LLM 网关 with reconnect host refresh and line wrapping), intent-following
IME switching (local `fcitx5-remote` / `ibus` Chinese in the writing panel and
English on the stage, remote auto-English before stage keys, streamed terminal
`typeToCompose: false` default, and overview 本机 column auto-folding to a 56 px
strip while nobody is connected in and no local rapp terminal runs), remote macOS Terminal consent prompts with screen preservation,
`Ctrl+Shift+V` Linux terminal paste with Wayland selection roundtrip, and the
enlarged 3-line non-blocking `WaitCard` stage overlay (for slow `Ctrl+Shift+T`,
新建, 恢复, standby 启动 and device-tab shell opens, with queued counts and
automatic switch to a remote Mac's desktop on consent), device-password login
for new devices (storing paired fingerprints in `local/paired.json` `0600`,
with password changes clearing paired devices, disconnecting active sessions,
immediately surfacing `需要密码` without stale post-login refusals, `输入密码`
re-authentication across overview/device/stage cards, and automatic
session reconnect), shared `WorkerSessionPort`/`LinuxSessionHost` embedded
sessions (with off-stage picture release and `host says:` takeover/disconnect
wording), up-to-4-cell multi-session layouts (title-row `新建布局 ▾` / `不用布局`
actions and dashed `＋ 新建布局 ▾` empty tile in the session dropdown, per-cell
menus for swapping/splitting/merging/clearing, draggable dividers, layout card
rename/copy/delete/drag-reorder, auto-opening layout sessions on load, per-cell
sizing and three fps tiers, `Ctrl+Alt+Shift+1..4` cell focus and
`Ctrl+Alt+Shift+Enter` or header double-click zoom, stage-height-preserving
peek with top-of-menu session `⋯` `布局` group `放进格子` / `回到布局` and `Esc`
return, ended-terminal `重开`, automatic reattach when placing detached sessions
into cells and layout detach guard, flush on quit, and private
`panes.json`/`layout-view.json` storage),
text-terminal protocol v3 (`hgen` history generation, frozen reading-view
scrollback with inertia and `回到最新`, trackpad/mouse-wheel `wheel`
forwarding to full-screen programs, automatic recovery from leftover alt-screen
and mouse-reporting modes once a dead full-screen program returns to the shell,
and automatic keyboard focus return to the
terminal stage when closing the writing panel), flowing bottom working-line
indicators on active session cards and Local `终端` rows (adapting pace to
duration, thickness/lamp pulse to device headroom, progress fill when reported,
and reduced-motion compliance), direct loopback HTTP connections bypassing
`HTTP_PROXY`/`HTTPS_PROXY` for local `rapp-center` and port-mapped services,
writing-panel draft preservation across stage/panel rebuilds, 终端-first /
桌面-second ordering across the Devices tab, 打开应用 menu, and two fixed
default cards per remote overview device column (`ov-default`), windowed launch
by default (`startFullscreen: false` on new installs) and full-width layout
cards matching session cards in the session dropdown, global settings
`语音识别` row (displaying `Whisper 本地识别`, local Whisper model status,
on-demand `下载`/`重试`, and live download progress via `LinuxSpeechChannel`),
hardened no-follow config reads (`read_nofollow`) and `rapp owner` CLI
dispatch, cross-platform candidate-channel isolation (`rapp/linux_candidates`),
one-click paste buttons in relay address/key dialogs, binary (1024-step)
memory display in load bars, foldable remote overview columns with aligned
headers and layout switching from overview, unified 9-digit device IDs with
automatic collision rotation, runtime device rename synced through
`rapp-center` `/devices/v1/…` (and `devices.json`), project-scope filtering
(全部 / 项目 / 自由区, 「其他 N」 folding, `#` project tags on cards,
scope-following layouts, detached-window hide/restore via `set_detached_hidden`,
and `Ctrl+Alt+Shift+[` back-to-previous-project shortcut), service components (`load` and opt-in `ai_usage` AI 用量 under 余力 / 组件 with
`rapp components`, `rapp tokens`, and `rapp statusline`), hold-to-talk
readiness / mid-word release tail, relay-backed center auto-discovery & guest
access, full center-service data sync (`prefs` open documents, `inputs` with
synced deletions, `pins`, `rules`, UTF-8 Chinese payloads, `rapp center prefs`,
and git-free data directory), equal overview metric blocks & folded device ID
badges, quiet lock icon for `不锁屏`, combined top-bar `全景`/scope button
(clicking icon opens overview, name/`▾` opens divider-free `全部`-first menu)
with adaptive project-name width, `Alt+Shift+←/→` cyclic scope switching,
project-pinned devices & persistent Local column in project/free-zone overview
(via device column `⋯` → `项目 ▸` or folded-badge context menu, including
`自由区` and `新项目…`, keeping pinned `终端`/`桌面` cards visible, directly
listing open terminals and apps per device column with attention-driven folding
and stable card positions (running, recently viewed, and favorited items stay
visible without jumping) and project unopened-member dashed cards, and filtering
favorites by project), back/forward
session history on top-bar `< >` alongside `最近` and `别处开着` in the top-bar
session dropdown, bundle-ID-free Open App picker sorted by favorites /
frequently opened / running (with remote macOS installed-app `其他应用` listing
and one-tap launch), multi-select `自由区` in `#` tags and overview `自由区`
card, clickable overview top-row metric tiles (`等你`/`在忙`/`流量` filtering
and `项目`/`算力` detail), existing-center warning before starting another
`rapp-center` (GUI & `rapp center on`), customizable writing-panel shortcut and
built-in voice input toggle in global settings, one-paste device connect strings
(`rapp connect` + Local copy / Add Device paste), local Unix-socket IPC
(`local/ipc.sock`) alongside loopback TCP, opt-in `host` patrol component and
prompt-gated `rapp-term` automation, `rapp emit --strict` delivery reasons,
split top-bar overview button (clicking icon or name opens overview, `▾` opens
scope menu, showing `全部` when selected), left-docked folded device badges
with flight animation (compact OS mark, without lanyard slot or icon ring),
`需要你` ignore/reminder log and equal-width AI usage detail tabs, restoring
hidden/minimized application windows before streaming on X11/Hyprland,
view-only client handling when another Mac account holds the screen,
`local/ports.json` IPC port discovery and multi-account update-owner status
copy, session-list standby peek (including `host-linux` quiet probe L1–L4
groundwork), and remote macOS Ghostty / Terminal consent hints share the macOS
0.15.161 layout and rules (including Hologram/Terminal/Ink themes, unified
`shared/projects.json` project sync, drag-to-reorder terminal apps in `term.json`
from both overview and Local settings, overview per-device `重连` reconnect,
fresh UDP ports on relay reconnect, the Open Source Licenses page, unified
two-line session cards with full-width titles, second-row actions, long-press
task details, and monospace `>_` CLI marks, timezone/region-aware
`rapphub.com/dl/` Whisper model downloads with mirror failover, OSC 7501
sub-agent status & SIGKILL waiting-state cleanup, OSC 7577 program-reported
terminal resume commands (`programResume` in `term.json`), OpenCode AI tool
status/restore/command-strip/button support (including >120-column windows and
scope-previewed Always Allow), clickable terminal files, folders (`FolderPage` / `res_dir`), temporary remote `localhost`
port leases (`feat/port-lease`, marked `临时` in `rapp share` and the Shares panel),
and URLs via `xdg-open` with linked document assets, remote Mac default-app open for large files,
file-fetch progress/speed/ETA and compressed image/video preview support,
customizable ask-before-download threshold, the `资源` fetched-files list,
and document card/outline companions (`rapp res card`/`toc`, stored in
`files/cards/` and shown/generated from the viewer),
terminal composer image/file attachments (up to 256 MB via `rapp-conn`),
`rapp auth` revocable key-vault passes (`local/auth/`, with IPv6 exposure check
and open-port/broken-pack diagnostics), `rapp host init/status/diff/decide/rules/emit/patrol/install/rename/cron/profile`
Host patrol CLI, component-side Host patrol (crew/sub-agent stop & error wake Host while keeping
crew chatter out of `需要你` / phone home when patrol is enabled, Host AI-tool re-login detection,
plus scheduled `rapp host cron` message & owner-approved command tasks via `host_cron`), Host settings
& 3-step onboarding (`host_get`/`host_set`/`host_init`/`host_act` immediate apply with retry/rollback
& conversation-preserving `立即上岗`/`重新上岗…`, 12-slider 4-group Soul Matrix tab synced to `SOUL.md`
with 7-day before/after profile comparison, scheduled tasks tab, unified AI tool table with Claude Code /
Codex / OpenCode / Antigravity / custom `其他…` + `agy` permission check, JSONC harness `local/` protection
& skill cleanup on tool switch, >5 busy-terminals Host reminder, labyrinth default avatar, English default
filenames with `rapp host rename` migration), Host profile/attendance/daily ledger & always-first grouped
Host/终端/桌面 overview & phone cards (Host-launched terminals indented under Host, device-menu
create/wake/jump & unified `⋯` card/device menu with `所有项目` scope), plain-language Agent message
cleanup (`看原文`) & component reasons (`怎么改`), Linux desktop parity additions (ffmpeg/ffprobe
compressed image/video `res_preview`, `rapp-host open-file` remote default-app file opening,
`rapp-host list-installed` & `desktop-app:` launching, Hyprland/X11 local terminal click-to-front,
Linux `voiceSwitchable` with dictation-app detection such as Superwhisper, and GTK drag-and-drop
into terminals via `rapp/attach`), and cross-harness skill generation, `rapp ctx` (`ls`/`here`/`init`/`speak on|off`) project
context discovery with center and vault status, `rapp term` local and
cross-device (`--on <device>`, `term_cmd` capability) terminal automation
with execution-permission gates (`--allow-once`/`--deny`/`--note`/`--hold`,
plain-language confirmation titles with collapsible raw commands,
inline terminal-window `y/n` confirmation bar & desktop `需要你` direct approval,
`全局设置 › 放行` with 30-day audit history, Host delegation suggestions, `这次不该放`,
14 default safe operations for Host, `rapp trust ls|close`, and `rapp audit`), terminal park/resume,
side-panel `盘点` session inventory, & history (`rapp term park`/`resume`/`hist`/`show`, `记录终端历史`), bundled JetBrains Mono & Symbols
Nerd Font Mono terminal fonts (fancy underlines, Powerline, Braille & Nerd
glyphs), and parent/child terminal tree grouping, and `rapp res add/card/toc/ls/get/put/link`
session resource & external share-link sharing (`res_link`, Markdown-to-HTML / image / video links
configured under 中心服务), alongside hardened multi-user & TCP relay support in
`rapp-relay`, with 99 default relayed streams per device and reliable TCP
close-line delivery).

Remote applications render inside the app. The standalone `./rapp-client` is
also available with native per-app windows. Embedded sessions can detach and
reattach without reconnecting. This release uses protocol v16 (compatible with
macOS 0.15.35–0.15.230); update both peers when coming from protocol v15. Incoming GUI
state rules are forwarded by the Linux client to compatible hosts (such as
macOS 0.15.35+) and safely ignored by the Linux desktop/app host. Off-stage and
hidden/minimized embedded or detached sessions pause pictures but keep activity
signals, then resume from the existing canvas. Minimization requires compositor
support; Wayland does not provide general window-occlusion detection.
Text, images, files and typed clipboard data can
be pasted, transferred, cancelled and pinned; files stream to disk with resume.
Folders cannot be attached. This machine can host desktops on Omarchy/Hyprland,
compatible wlroots compositors, and X11. Hyprland (toplevel export/mapping) and
X11 (Composite) also share isolated applications across monitors, with window
focus, move, resize, close and cover protection. Other applications are excluded
from app captures even when they cover the target. Host clipboard observation,
typed paste, file upload/download, resume, view crops, adaptive network saving,
input source selection and AT-SPI menus/focus/password-field hints are supported.
X11 text insertion requires xdotool. Native features depend on the compositor
and applications exposing their corresponding protocols/accessibility metadata.
Hyprland toplevel export clips popups to their parent surface; X11 includes
separate popup surfaces. GNOME/KDE Wayland portal hosting is not implemented.
Verified Hyprland lock notifications allow password entry to a same-session
hyprlock/swaylock or verified Omarchy Quickshell lock screen. Other lock screens
require local unlock; a logind hint alone never authorizes automatic password
typing. Actual account unlock is not part of the isolated regression suite.
Writing panels optionally render inline candidates with Fcitx5's sumicandidates
addon (org.fcitx.Fcitx.SumiCandidates1). Without that separately installed addon,
the system candidate window remains available. Rapp does not install or restart
the input method. Composition and commits remain owned by the local input method.
Linux can share ports and text terminals. New terminal windows require a graphical
session, a supported terminal app, and a working systemd user manager.
They run in separate transient user services and survive a rapp-service restart.
Run `rapp share`, `rapp unshare`, `rapp hosts`, `rapp connect`, `rapp pipe`, `rapp term`
(`ls` / `open` / `send` / `read` / `wait` / `end` / `hist` / `show` / `restore --list|--forget|<number|name>...`), `rapp center` (`on` / `off` /
`prefs`, with `rapp state` kept as an alias), `rapp load` (`pick` / `--top` /
`--json`), `rapp components` (`on` / `off` / `set` / `--json`), `rapp tokens`
(`tasks` / `daily` / `pick` / `--refresh` / `--json`), `rapp statusline`
(`--agy`), `rapp emit` (`done` / `ask` / `info` / `clear`, with `--key` / `--json` / `--strict`),
`rapp res` (`add` / `card` / `toc` / `ls` / `get` / `put` / `link`, with `--json`), `rapp ctx` (`ls` / `here` / `init` / `speak on|off`),
`rapp gather` (`add` / `list` / `watch` / `drop` / `status`), `rapp canvas` (`new` / `add` / `set` / `check` / `rules` / `show` / `export`),
`rapp auth` (`give` / `take` / `ls` / `run`), `rapp trust` (`ls` / `close`), `rapp audit` (`--days N` / `--json`),
`rapp app` (`ls` / `send` / `wait` / `read` / `clear` / `key`), `rapp lock` (`set` / `off` / `public on|off`), `rapp wipe`,
`rapp diag` (`show` / `apply` / `log` / `prompt`), `rapp screen` (`status` / `install` / `uninstall`, macOS),
or `rapp update` (`status` / `check` / `rollback`, with `--json`) for CLI access; on Linux
online self-replacement is disabled (`not_launchd`, exit 7) and directs to the
release packages, while `rapp update status` reports the installed version.
No arguments opens the GUI; `./rapp-gui` opens it explicitly.
For direct LAN access, allow the service's UDP listener (default 22028) from the
intended peers. TCP 22029 (IPC) and TCP 28000-28999 (share numbers and visitor mappings) bind only to
localhost and do not need inbound LAN rules. UDP 22026 is for a separate relay.
Use Local / 本机 for the actual port and read-only UFW diagnostics; an empty log
does not prove that the network or firewall allows the connection.
Local configuration and saved hosts are not included.
The package does not start a background service at installation. The first time
rApp opens, it installs and enables the user systemd service by itself; later,
Local / 本机 → Start / 启动 does the same, and a stopped service stays stopped.
The service is brought back however often it fails (StartLimitIntervalSec=0). Multi-device data (layouts, projects, phrases, input history,
pins, rules, apps) syncs through `rapp-center` without requiring git.
Start/restart also refreshes the executable path after moving a portable bundle.
Stop stops the current process; to turn off login startup, run:
  systemctl --user disable --now rapp-service.service

Data is in ~/rapp, or RAPP_HOME / the data-root pointer in $XDG_CONFIG_HOME/rapp
(~/.config/rapp by default). Upgrading copies old configuration without deleting
it, including saved hosts and projects from client-only installations.
Pinned text survives restart in clipboard/; binary pins are in files/.
Downloads use files/transfers/ (override with RAPP_DOWNLOADS). Credentials stay in local/.
The Data directory / 数据目录 section can change the location.
Linux logs are in $XDG_STATE_HOME/rapp (~/.local/state/rapp by default).
See BUILD-INFO.json for the exact source revision and build environment.
''')
PY
archive="$dist_dir/$name.tar.gz"
tar -C "$work" -czf "$archive" "$name"
cp "$archive" "$work/"
cat > "$work/PKGBUILD" <<PKG
pkgname=rapp-omarchy
pkgver=$version
pkgrel=$package_revision
pkgdesc='Remote apps, text terminals and port sharing (Omarchy/Arch)'
arch=('x86_64')
license=('GPL-3.0-only')
url='https://github.com/wizlijun/rapp'
depends=('glibc>=2.39' 'gcc-libs' 'gtk3' 'gtk4>=4.12' 'at-spi2-core' 'libxkbcommon' 'libayatana-appindicator' 'xdg-utils' 'systemd' 'libpulse' 'bubblewrap' 'socat'$rt_depends)
optdepends=('xdotool: text insertion into an X11 host desktop'
            'ffmpeg: 手机上看这台的图片和视频预览'
            $rt_optdepends)
provides=('rapp=$version')
conflicts=('rapp')
options=('!strip' '!debug')
source=('$name.tar.gz')
sha256sums=('$(sha256sum "$archive" | cut -d' ' -f1)')
package() {
  install -d "\$pkgdir/opt/rapp" "\$pkgdir/usr/bin"
  cp -a "\$srcdir/$name/." "\$pkgdir/opt/rapp/"
  for binary in rapp rapp-client rapp-host rapp-hub rapp-service rapp-term rapp-center rapp-cli; do
    ln -s "/opt/rapp/\$binary" "\$pkgdir/usr/bin/\$binary"
  done
  install -Dm644 "\$srcdir/$name/LICENSE" "\$pkgdir/usr/share/licenses/rapp-omarchy/LICENSE"
  install -Dm644 "\$srcdir/$name/rapp.desktop" "\$pkgdir/usr/share/applications/rapp.desktop"
  install -Dm644 "\$srcdir/$name/rapp.png" "\$pkgdir/usr/share/icons/hicolor/256x256/apps/rapp.png"
}
PKG
(cd "$work" && PKGDEST="$dist_dir" makepkg --noconfirm)
(cd "$dist_dir" && sha256sum "$name.tar.gz" "$package" > "$checksums")
printf 'Release artifacts are in %s\n' "$dist_dir"
