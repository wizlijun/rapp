# host-core: where the Swift host went

`rapp-host-core` is the platform-free half of the Windows host (spec §5.3, §6). The Swift
host under `Sources/rapp-host/` and the shared rules under `Sources/RappCore/` are the
reference: when the two disagree, Swift is right and host-core is fixed.

`tests/porting.rs` holds this file to the sources:

- `swift_digests_are_current`: every file in part 3 still has its digest, and no file was
  added to or removed from the two directories. A failure names the file. Then check
  host-core against the change, and update the row and the digest here.
- `every_row_names_a_real_test`: every `file::test_name` in part 1 is a real `fn` in
  `rust/host-core/tests/` or `rust/testkit/tests/`.
- `every_swift_host_line_is_mapped`: the ranges in part 1 cover every line of every file in
  `Sources/rapp-host/`.

A row with no test is allowed only when its third column says "platform:" (phase D tests it
on the real platform) or "not on Windows".

What several macOS accounts on one Mac need (multi-account spec §4, §5, and phase 2) is macOS only and
host-core does not follow it: `ConsoleWatcher.swift`, `Console.swift`, `startConsole` / `consoleLooked` /
`captureStopped` in `Server.swift`, the `Console.lockedHere()` checks before unlock typing and `Console.here()`
before locking, `PowerHold` holding the display and declaring activity only while on the screen, and
`WindowCapture.restart()` after an account switch. A Windows host has `OpenError::SessionDisconnected` instead.

## 1. `Sources/rapp-host/` mapping

| Swift | What it does | host-core | Test |
|---|---|---|---|
| `Sources/rapp-host/AppAX.swift:1-130` | Reads an app's window into the tree `rapp app` judges (largest window, `AXManualAccessibility` first, 1 s timeout, depth 80, 30000 nodes; a read that hit either limit is marked `cut`) and keeps the element at each path for the steps. | not on Windows yet: `rapp app` 第一期 runs on the Mac only | - |
| `Sources/rapp-host/AppMac.swift:1-240` | `rapp-host app` on the Mac: `MacAppDriver` (set value, focus set and read back, keys posted to the app's process, 投给 app 进程的删除、回车、Esc（Esc 也关掉占着焦点的补全菜单）, press, restore / minimize, activate and give the front back, uptime clock), `MacAppHost` (running apps, version, the lock file per app waited for at most 90 s), `runApp`. | not on Windows yet: `rapp app` 第一期 runs on the Mac only | - |
| `Sources/rapp-host/AppStateWatcher.swift:1-17` | Reads the target app's version for state-rule packs. | `session::hints` `start_app_state` (version from platform: `TargetOps::version`) | `state_rules::rule_pack`, `host_session::state_rules_report` |
| `Sources/rapp-host/AppStateWatcher.swift:18-52` | The watcher: one engine per session, its thread and limits. | `session::hints` `AppState::new`, `run` | `host_session::state_rules_report` |
| `Sources/rapp-host/AppStateWatcher.swift:53-88` | `setRules`: decodes a pack, refuses one too large or for another app, with Swift's texts. | `session::hints` `Session::state_rules`, `AppState::set_rules` | `host_session::oversized_rules_are_rejected_with_swift_text`, `state_rules::rule_pack` |
| `Sources/rapp-host/AppStateWatcher.swift:89-107` | `setWindow` and `seed`: which window the rules sample, and the first report. | `session::hints` `AppState::set_window` | `host_session::state_rules_report` |
| `Sources/rapp-host/AppStateWatcher.swift:108-125` | `offer` and `stop`: frames handed to the engine, at most one waiting. | `session::hints` `AppState::stop`, `round` | `host_session::state_rules_report` |
| `Sources/rapp-host/AppStateWatcher.swift:126-176` | `tick` and `sample`: runs the detectors on a frame and sends a changed report. | `state::engine`, `session::hints` `AppState::engine`, `sample` | `state_rules::state_engine`, `state_rules::reports_fit_the_wire_limit` |
| `Sources/rapp-host/ClipboardWatcher.swift:1-22` | `fitted`: the clipboard text cut to the wire limit on a character boundary. | `clipboard` | `rules_clip::clip_text_never_splits_a_scalar` |
| `Sources/rapp-host/ClipboardWatcher.swift:23-63` | Starts and stops polling the host clipboard. | `session::clip` `start_clipboard`, `stop_clipboard`, watcher `run` | `host_session::host_copy_is_announced` |
| `Sources/rapp-host/ClipboardWatcher.swift:64-89` | `tick`, `read`, `noteOwnWrite`: a new change count is read once; the host's own writes are not echoed. A copy whose content is not sent (a password, too much to keep) goes as `clip` 0. | `session::clip` watcher `tick`, paster `note_own_write` (platform: `ClipboardOps::change_count`, `read`) | `host_session::host_copy_is_announced`, `host_session::paste_does_not_restore_over_a_newer_copy`, `host_session::paste_when_the_target_stays_behind_fails_with_the_fixed_text` |
| `Sources/rapp-host/ClipboardWatcher.swift:90-149` | `capture`, `captureFiles`, `captureImage`: text, files and images into the transfer store. | `session::clip` `capture`, `capture_files`, `png_size`; `transfers` | `host_session::host_copy_is_announced`, `transfers::clip_store_matches_swift` |
| `Sources/rapp-host/ConsoleWatcher.swift:1-68` | `Console`, `postHere` and the watcher: whether this login session is on the screen; input posted into this session only, on the screen or in the background, or with `serve --relay-input` written to stdout for `rapp-host screen` (`eventPoster`). | not on Windows: several macOS accounts on one Mac (multi-account spec §4, §5); a Windows host has `OpenError::SessionDisconnected` | - |
| `Sources/rapp-host/CoverCloser.swift:1-58` | Closes the window of another app that covers B's press. | platform: `ControlOps::close_cover`; `session::hints` `dismiss_cover` | `host_session::cover_is_announced_every_5s_and_dismissed` |
| `Sources/rapp-host/FocusReader.swift:1-63` | The focus reader: one query at a time on its own thread. | `session::hints` `focus_ask`, `run_focus_job` | `host_session::focus_region_after_click` |
| `Sources/rapp-host/FocusReader.swift:64-104` | `query`, `stop`, `run`: a query with a deadline; a slow one is abandoned. | `session::hints` `run_focus_job`; `query` | `host_session::slow_focus_query_is_abandoned`, `rules_focus::query_rules_match_swift` |
| `Sources/rapp-host/FocusReader.swift:105-190` | `read` and `attributes`: the accessibility chain from the focused element up. | platform: `ControlOps::focus_chain` | phase D |
| `Sources/rapp-host/FocusReader.swift:191-216` | `installObserver`: keyboard focus moves. | platform: `ControlOps::keyboard_changed` | phase D |
| `Sources/rapp-host/FocusSession.swift:1-49` | The focus session: tracker, pane rules and state for one session. | `session::hints` `FocusSession::new`; `focus::tracker`, `focus::pane` | `rules_focus::focus_tracker_matches_swift`, `rules_focus::focus_pane_matches_swift` |
| `Sources/rapp-host/FocusSession.swift:50-94` | `start`, `input`, `windows`, `locked`: what the tracker hears. | `session::hints` `sync_focus`, `windows_changed`, `focus_windows`, `focus_input`, `focus_locked` | `host_session::focus_region_after_click` |
| `Sources/rapp-host/FocusSession.swift:95-160` | `stop`, `dispatch`, `ask`, `answered`, `emit`: queries out, `focusRegion` back. | `session::hints` `focus_tick`, `focus_dispatch`, `focus_answered`, `focus_emit`, `encoded` | `host_session::focus_region_after_click`, `host_session::slow_focus_query_is_abandoned` |
| `Sources/rapp-host/InputInjector.swift:1-41` | The injector: held keys and buttons, the session's display. | `session::input` `input_ready`; `input::HeldInput` | `rules_input::held_input_matches_swift` |
| `Sources/rapp-host/InputInjector.swift:42-89` | `handle`: text in 20-unit chunks, keys, scroll, each mapped to A's display. | `session::input` `inject` (platform: `InputOps::text`, `key`, `scroll`) | `host_session::typed_text_arrives_in_20_unit_chunks` |
| `Sources/rapp-host/InputInjector.swift:90-129` | `mouse`: presses with click counts; drops a press another app covers. | `session::input` `mouse` (platform: `InputOps::mouse`, `ControlOps::cover_at`) | `host_session::click_count_reaches_the_platform`, `host_session::cover_is_announced_every_5s_and_dismissed` |
| `Sources/rapp-host/InputInjector.swift:130-146` | `releaseAll`: every held key and button let go at session end. | `session::input` `release_all_input` (platform: `InputOps::release`) | `host_session::keys_and_buttons_released_at_session_end` |
| `Sources/rapp-host/InputInjector.swift:147-185` | `clearToPointerInput`: a press on an elevated window is refused and B is told. | `session::input` `clear_to_pointer_input`, `elevated_at`, `input_blocked_by` (platform: `InputOps::blocked_by`) | `host_session::elevated_window_reports_input_blocked` |
| `Sources/rapp-host/InputInjector.swift:186-215` | `topOwner`, `displayBounds`: which app owns the point; the point kept on the display. | `session::input` `top_owner`, `point_on_display`; `hit_test` | `rules_windows::hit_test_matches_swift` |
| `Sources/rapp-host/InputInjector.swift:216-229` | `activateIfNeeded`: the target comes to the front before input; with an empty window table (every window hidden or minimized meanwhile) one is brought back first. | `session::input` `activate_if_needed` (platform: `TargetOps::activate`, which restores a minimized window itself) | `host_session::click_count_reaches_the_platform` |
| `Sources/rapp-host/InputInjector.swift:230-249` | `post` and `globalPoint` (also by window id, for the menu paste check): the system event, in global points. | `session::input` `point_on_display` (platform: `InputOps::mouse`, `key`, `scroll`) | phase D |
| `Sources/rapp-host/InputSourceWatcher.swift:1-16` | The input-source state B is told about (v8). | `platform::InputSource`; `session::session` `sent_input_source` | `host_session::input_source_is_reported_and_selected` |
| `Sources/rapp-host/InputSourceWatcher.swift:17-68` | `InputSources.current` and `select`: the system's keyboard sources. | platform: `InputSourceOps::current`, `list`, `select`, `select_english` | phase D |
| `Sources/rapp-host/InputSourceWatcher.swift:69-103` | The watcher: a changed source is sent to B. | `session::session` `start_input_source`, `send_input_source` | `host_session::input_source_is_reported_and_selected` |
| `Sources/rapp-host/main.swift:1-29` | Usage text and argument parsing. | `cli` `parse_host_arguments`; `run` `USAGE_TEXT` | `cli::host_arguments_match_swift` |
| `Sources/rapp-host/main.swift:30-44` | Permissions: screen capture and accessibility (a `--relay-input` host needs screen capture only). | platform: `Platform::permissions`; `cli` `check_json` | `cli::check_json_carries_platform_fields` |
| `Sources/rapp-host/main.swift:45-64` | The app listing: apps with windows, desktop entries first. | `cli` `shareable_apps`, `apps_json`, `apps_text` | `cli::apps_json_starts_with_the_desktop_main_display_first`, `cli::apps_json_without_displays_has_no_desktop_entry` |
| `Sources/rapp-host/main.swift:65-77` | The installed apps (plan 2026-12-04-rapp-installed-apps): the Mac's app folders, Finder names, Spotlight's use; rApp itself left out. | not on Windows yet: Windows lists its installed apps later, in its own change | - |
| `Sources/rapp-host/main.swift:78-94` | Opening a file with the Mac's default app for it (session-resources spec §16), unless that app runs what it opens. | not on Windows: only a macOS device opens files for another one | - |
| `Sources/rapp-host/main.swift:95-100` | `version`. | `run::run`; `cli` `version_json` | `cli::version_reports_crate_version_and_platform` |
| `Sources/rapp-host/main.swift:101-112` | `list-apps`. | `run::run` (platform: `Platform::applications`) | `host_session::list_apps_check_version_lock_json` |
| `Sources/rapp-host/main.swift:113-122` | `list-installed`: the installed apps as JSON (macOS only). | `run::run` (prints not supported, exit 1; the service offers it only on macOS) | `host_session::list_installed_is_not_supported`, `cli::host_arguments_match_swift` |
| `Sources/rapp-host/main.swift:123-133` | `open-file`: the app the file is open in, as JSON, or why not (macOS only). | `run::run` (prints not supported, exit 1; the service offers it only on macOS) | `host_session::open_file_is_not_supported`, `cli::host_arguments_match_swift` |
| `Sources/rapp-host/main.swift:134-141` | `check`, `--prompt` accepted and ignored. | `run::run` | `cli::check_prompt_is_accepted_and_ignored` |
| `Sources/rapp-host/main.swift:142-155` | `lock`: locks A, reports ok, already or failed. | `run::run`; `cli` `lock_json` (platform: `LockOps::lock`) | `host_session::lock_command_reports_ok_already_failed`, `cli::lock_json_lines` |
| `Sources/rapp-host/main.swift:156-179` | `stay-awake`: holds the Mac awake (reason `rapp: 不锁屏`) until stdin closes or SIGTERM; Windows answers not supported. | `run::run` (prints not supported, exit 1) | `cli::host_arguments_match_swift` |
| `Sources/rapp-host/main.swift:180-182` | `screen`: runs `ScreenPoster` (follow-the-screen spec §5). | not on Windows: several macOS accounts on one Mac; the screen has one owner on Windows | - |
| `Sources/rapp-host/main.swift:183-185` | `app`: runs `runApp` (`rapp app`). | not on Windows yet: `rapp app` is macOS only in this phase | - |
| `Sources/rapp-host/main.swift:186-227` | `serve` and its stdin commands (`quit`, `kick`, `peer`, `yield`, `probe`), exit on EOF; `--relay-input` sends input events to stdout instead of posting them and always writes JSON lines (its exit too). | `run::run`; `cli` `parse_worker_command`; `session::server` `Server` | `host_session::quit_exits_0`, `host_session::stdin_eof_exits_0`, `cli::worker_commands_match_swift` |
| `Sources/rapp-host/MenuBarReader.swift:1-78` | Reads the app's menu bar for `menuBar` (17). | not on Windows: no menu mirror, `menuPick` ignored (spec §6.3, §6.8, §2.2) | `host_session::menu_pick_is_ignored` |
| `Sources/rapp-host/PasteMenuItem.swift:1-48` | `PasteMenuItem.at`: the element under a press, or up to 3 ancestors; the first menu item decides: enabled and a paste title. Each call may take 0.15 s; anything unsure is not paste. | platform: `ControlOps::paste_item_at` (Windows: `win::uia` `paste_item_at`, UIA `ElementFromPoint`, 150 ms for the whole check); titles: `session::menu_paste` `is_paste_title` | - |
| `Sources/rapp-host/Paster.swift:1-46` | The paster: one paste at a time, a queue behind it. | `session::clip` `paste`, paster `run` | `rules_clip::paste_session_matches_swift` |
| `Sources/rapp-host/Paster.swift:47-87` | `paste`, `write(_:done:)` and `end`: text inline, an item from the store, a missing item refused; a menu paste's text queued like `clipSet`, unanswered. | `session::clip` `paste`, `paste_reply`, `write_then_inject` | `host_session::paste_text_inline`, `host_session::paste_item_not_uploaded`, `host_session::sf_261212_06_paste_item_writes_before_the_press` |
| `Sources/rapp-host/Paster.swift:88-128` | `next` and `finish`: the next queued paste, `pasted` back to B (a menu paste's `done` instead). | `session::clip` `paste_next`, `paste_finished`, paster `finish`, `menu_paste_resume` | `host_session::put_then_paste_a_file` |
| `Sources/rapp-host/Paster.swift:129-164` | `noteOwnWrite` and `write`: the item on the clipboard. `clipSet` stops here: no key, nothing restored. | `session::clip` paster `note_own_write`, `write` (platform: `ClipboardOps::write`) | `host_session::paste_text_inline`, `host_session::clip_set_writes_the_clipboard_and_nothing_else`, `host_session::a_paste_before_clip_set_does_not_restore_over_it` |
| `Sources/rapp-host/Paster.swift:165-203` | `waitFrontmost` and `sendPaste`: the target in front, then the paste key; locked A fails with the fixed text. | `session::clip` paster `wait_frontmost` (platform: `InputOps::paste_key`) | `host_session::paste_when_locked_fails_with_the_fixed_text`, `host_session::paste_when_the_target_stays_behind_fails_with_the_fixed_text` |
| `Sources/rapp-host/Paster.swift:204-239` | `takeSnapshot` and `restoreOnMain`: the old clipboard back, unless something newer was copied. | `session::clip` `paste_restore_check`, paster `restore`, `read` (platform: `ClipboardOps::snapshot`, `restore`) | `host_session::paste_does_not_restore_over_a_newer_copy` |
| `Sources/rapp-host/PowerHold.swift:1-78` | Keeps A awake while a session is open; on macOS the display hold and the user activity only while this session is on the screen (multi-account phase 2, not on Windows). | `session::session` `stay_awake` (a `lock::StayAwake` on a lock handle of its own; the three log lines); platform: `LockOps::stay_awake` | `rules_lock::lock_rules_match_swift`, `host_session::stay_awake_spans_the_session`, `host_session::a_refused_hello_never_holds_a_awake`, `host_session::a_refused_stay_awake_is_logged_and_never_released` |
| `Sources/rapp-host/ScreenLocker.swift:1-24` | Locks the screen for `lock`; refused while another macOS account has the screen (not on Windows). | platform: `LockOps::lock`; `lock` `lock_screen` | `host_session::lock_command_reports_ok_already_failed`, `rules_lock::lock_rules_match_swift` |
| `Sources/rapp-host/ScreenPoster.swift:1-157` | `eventPoster` (where `postHere` sends), `relayEventsTo`, `gateEvent`, `inputEdge`, and `rapp-host screen`: who is on the screen (IOConsoleUsers), relayed input posted only while it is the owner it was meant for (an up for something that went down on that screen always), `hand_over`. | not on Windows: several macOS accounts on one Mac; a Windows host has `OpenError::SessionDisconnected` | - |
| `Sources/rapp-host/SecureFocusWatcher.swift:1-65` | Watches for keyboard focus in a password field; tells B on a change. | `session::hints` `check_secure_focus` | `host_session::secure_focus_follows_the_platform` |
| `Sources/rapp-host/SecureFocusWatcher.swift:66-110` | `readSecure` and `installObserver`: the focused element's role. | platform: `ControlOps::secure_focus` | phase D |
| `Sources/rapp-host/Server.swift:1-14` | `describe`: one message as a log line, never its text. | `session::session` `kind_name`, `client_description` | `host_session::listening_then_ready` |
| `Sources/rapp-host/Server.swift:15-101` | The server: listen, `kick`, `stop`, `peer`, `probe` (a port marked as a probe, newest 16 kept; acknowledged with the `probing` event). | `session::server` `Server::start`, `kick`, `stop`, `peer`, `probe` | `host_session::listening_then_ready`, `host_session::kick_ends_the_session`, `host_session::a_probe_never_takes_over` |
| `Sources/rapp-host/Server.swift:102-128` | `yieldTo`, `accept`, `reject`. | `session::server` `Server::yield_to`, `accept_loop`, `Inner::reject` | `host_session::yield_blocks_input_for_1s`, `host_session::wrong_token_is_rejected` |
| `Sources/rapp-host/Server.swift:129-193` | `route`: a hello takes over only if it would be accepted; a probe's hello is refused `busy` instead (its mark used once); `fetch`/`put` become side connections. | `session::server` `Inner::route` | `host_session::second_hello_takes_over`, `host_session::a_probe_never_takes_over`, `host_session::fifth_side_connection_is_refused` |
| `Sources/rapp-host/Server.swift:194-263` | `Intake`: the first message within 5 s, or the connection is dropped. | `session::intake` `first_message`, `read_timeout`, `bad_data_reason` | `host_session::silent_client_is_dropped_after_5s`, `host_session::wrong_app_is_rejected` |
| `Sources/rapp-host/Server.swift:264-401` | The session's fields and `init` (`quiet` for a probe). | `session::session` `Session::spawn` | `host_session::listening_then_ready` |
| `Sources/rapp-host/Server.swift:402-433` | `start` and `drain`: the reader and the writer. | `session::session` `run`, `spawn_reader`, `flush_send_error` | `host_session::disconnect_mid_frame_cleans_up` |
| `Sources/rapp-host/Server.swift:434-452` | `receive`: bad data ends the session, not the worker. | `session::session` `spawn_reader` | `host_session::garbage_ends_the_session_not_the_worker` |
| `Sources/rapp-host/Server.swift:453-489` | `handle` and `process`: while a menu paste's write is pending every message waits (`deferred`); then the yield gate (`clipHold` passes it too), then `hello` checks token, app and version. | `session::session` `handle`, `process`, `gated`, `hello` | `host_session::version_mismatch_is_rejected`, `host_session::yield_blocks_then_releases`, `host_session::sf_261212_06_paste_item_writes_before_the_press` |
| `Sources/rapp-host/Server.swift:490-517` | Input (a left press that picked the menu's 「粘贴」 goes to `writeThenInject`), `setStream`, `ping`, `resize` dispatch. | `session::session` `handle`; `session::input` `input`, `menu_paste_press` | `host_session::set_stream_changes_mode`, `host_session::menu_pick_is_ignored` |
| `Sources/rapp-host/Server.swift:518-535` | `focus`, `close`, `move`. | `session::input` `focus_window`, `close_window`, `move_window`; `geometry` (platform: `WindowOps::raise`, `close`, `move_to`) | `host_session::window_commands_reach_the_platform`, `host_session::a_window_that_will_not_move_is_logged`, `host_session::desktop_session_shows_the_main_display` |
| `Sources/rapp-host/Server.swift:536-553` | `menuPick`. | `session::session` `handle` (passes the yield gate, `gated`; then always the "no longer has" branch, `:490-494`: no menus on Windows, spec §6.3) | `host_session::menu_pick_is_ignored` |
| `Sources/rapp-host/Server.swift:554-577` | `paste` and `clipSet`, `clipHold` (held in memory only; a session without the clipboard drops it), `selectInput`, `frameAck`. | `session::clip` `paste`, `clip_hold`; `session::input` `select_input`; `session::session` `handle` | `host_session::paste_text_inline`, `host_session::input_source_is_reported_and_selected`, `host_session::unacknowledged_controller_gets_bounded_frames`, `host_session::sf_261212_06_right_press_only_holds`, `host_session::sf_261212_06_session_without_clipboard_writes_nothing` |
| `Sources/rapp-host/Server.swift:578-596` | `unlock`, `dismissCover`, `setView`, `stateRules`; the types the host never handles. | `session::session` `handle` | `protocol::not_handled_is_exactly_17_18_28`, `host_session::set_view_narrows_the_picture` |
| `Sources/rapp-host/Server.swift:597-632` | `dismissCover` and `covered`: the cover named every 5 s, closed on request. | `session::hints` `dismiss_cover`, `covered` | `host_session::cover_is_announced_every_5s_and_dismissed` |
| `Sources/rapp-host/Server.swift:633-666` | `activated` and `startHints`: an app opened by input is announced. | `session::hints` `start_hints`, `hints_tick`, `check_opened_app` (platform: `WindowOps::opened_app`) | `host_session::app_opened_after_input_only` |
| `Sources/rapp-host/Server.swift:667-708` | `startConsole`, `consoleLooked`, `captureStopped`: the screen followed for the log; a capture that stops within 12 s of a switch starts again (`restartsCapture`). | not on Windows: several macOS accounts on one Mac (multi-account spec §4); a Windows host has `OpenError::SessionDisconnected` | - |
| `Sources/rapp-host/Server.swift:709-771` | `inject`, `menuPasteText`, `writeThenInject`, `resumeDeferred`: the right-click menu's 「粘贴」 (SF-261212-06). A key press or typed text drops the held text; a left press on a paste item waits for the text to be written (at most 1 s, then it goes anyway), goes in, and what arrived meanwhile follows in order; the write is reported as a B-to-A text transfer. | `session::input` `menu_paste_press`, `inject`; `session::clip` `write_then_inject`, `menu_paste_resume`, `menu_paste_timed_out`; `session::menu_paste` `MenuPaste` (platform: `ControlOps::paste_item_at`) | `host_session::sf_261212_06_paste_item_writes_before_the_press`, `host_session::sf_261212_06_other_item_closed_menu_or_ten_seconds_write_nothing`, `host_session::sf_261212_06_no_right_press_empty_or_long_text_write_nothing` |
| `Sources/rapp-host/Server.swift:772-821` | `admit`, `yielded`, `startInputTimer`, `decoratedWindow`. | `session::session` `admit`, `yielded`; `session::input` `decorated_window` | `host_session::yield_blocks_then_releases` |
| `Sources/rapp-host/Server.swift:822-836` | `appDisplayName`: the name in `ready`. | `session::session` `app_display_name` | `host_session::listening_then_ready` |
| `Sources/rapp-host/Server.swift:837-859` | `waitForUnlock`: an app session started on a locked A waits, then shows. | `session::session` `wait_for_unlock`, `locked_canvas`, `lock_wait_tick` | `host_session::app_session_started_locked_waits_then_shows`, `host_session::locked_start_announces_the_app_display` |
| `Sources/rapp-host/Server.swift:860-901` | `startCapture`: opens the app (quietly for a probe), refuses with the fixed reasons. | `session::session` `start_app`, `app_opened` (platform: `Platform::open`, `Platform::open_quiet`) | `host_session::cannot_open_reports_the_reason`, `host_session::a_probe_opens_quietly_and_a_plain_hello_takes_it_over`, `cli::open_error_reasons_are_fixed` |
| `Sources/rapp-host/Server.swift:902-954` | `captureReady`: `ready`, the window table, the first frame, density capped by the display. | `session::session` `app_opened`, `ceiling`; `session::capture` `start_capture_thread` | `host_session::density_is_capped_by_the_display_scale`, `host_session::listening_then_ready` |
| `Sources/rapp-host/Server.swift:955-972` | `startTimers`: the 1 s tick and the window poll. | `session::session` `start_timers`, `start_window_poll` | `host_session::stats_event_every_second` |
| `Sources/rapp-host/Server.swift:973-1023` | `startDesktop` and `desktopReady`: the whole display, one fixed window. | `session::session` `start_desktop`, `desktop_ready`; `desktop` | `host_session::desktop_session_shows_the_main_display`, `rules_windows::desktop_matches_swift` |
| `Sources/rapp-host/Server.swift:1024-1035` | `sendLocked`: the lock state, only when it changed. | `session::session` `send_locked` | `host_session::unlock_with_a_wrong_password`, `host_session::unlock_when_not_locked` |
| `Sources/rapp-host/Server.swift:1036-1079` | `unlock`: types B's password at the lock screen, one typist at a time; ignored when input is relayed (`serve --relay-input`: a host that only captures). | not on Windows: relay mode is macOS only; `session::unlock` `unlock`; `lock` `type_unlock_password`, `with_unlock_lock` | `host_session::unlock_with_the_right_password`, `host_session::password_never_leaves`, `host_session::disconnect_while_typing_frees_the_lock` |
| `Sources/rapp-host/Server.swift:1080-1106` | `startClipboard`: the store and the watcher, main display only for a desktop. | `session::clip` `start_clipboard`, `lock_store` | `host_session::host_copy_is_announced` |
| `Sources/rapp-host/Server.swift:1107-1142` | `tableChanged` and `applyRegion`: the window table and the captured region. | `session::session` `table_changed`, `apply_region`; `session::tracker` `window_table` | `host_session::window_added_and_removed`, `host_session::set_view_narrows_the_picture`, `host_session::empty_region_sends_no_frame` |
| `Sources/rapp-host/Server.swift:1143-1202` | `frameArrived`, `quantizeAndSubmit`, `submit`: frames into tiles. | `session::capture` `frame_arrived`, `quantize_frame`; `tile`; `quantize` | `host_session::scroll_arrives_as_copy_tiles`, `tile::frames_match_swift` |
| `Sources/rapp-host/Server.swift:1203-1250` | `makePacedSender`, `applyLevel`, `syncFocus`, `levelChanged`: pacing and saving levels. | `session::session` `make_paced_sender`, `apply_level`, `level_changed`; `pacing` | `host_session::unacknowledged_controller_gets_bounded_frames`, `pacing::paced_sender_matches_swift` |
| `Sources/rapp-host/Server.swift:1251-1278` | `tick`: stats, liveness of the target. | `session::session` `tick` | `host_session::stats_event_every_second`, `host_session::target_exit_ends_the_session` |
| `Sources/rapp-host/Server.swift:1279-1315` | `startInputSource`, `sendInputSource`, `selectInput`. | `session::session` `start_input_source`, `send_input_source`; `session::input` `select_input` | `host_session::input_source_is_reported_and_selected`, `host_session::a_failed_english_switch_says_why`, `host_session::an_english_switch_that_does_not_take_is_logged_once` |
| `Sources/rapp-host/Server.swift:1316-1351` | `streamDescription` and `setStream`. | `session::session` `stream_description`; `session::capture` `set_stream`, `set_stream_request` | `host_session::set_stream_changes_mode`, `host_session::pause_mode_change_resumes_full` |
| `Sources/rapp-host/Server.swift:1352-1363` | `resize`: content size plus the title row, kept on the display. | `session::input` `resize_window`; `geometry` (platform: `WindowOps::resize`) | `host_session::window_commands_reach_the_platform` |
| `Sources/rapp-host/Server.swift:1364-1404` | `setPaused`, `updateCapture`, `send`, `transmit`. | `session::capture` `set_paused`; `session::session` `send`, `transmit`, `write`; `pause` | `host_session::pause_and_resume`, `pacing::pause_outbox_matches_swift` |
| `Sources/rapp-host/Server.swift:1405-1414` | `fail`: an error to B, then the end. | `session::session` `fail` | `host_session::capture_error_ends_the_session` |
| `Sources/rapp-host/Server.swift:1415-1431` | `scheduleMenuRead`. | not on Windows: no menu mirror (spec §6.3) | `host_session::menu_pick_is_ignored` |
| `Sources/rapp-host/Server.swift:1432-1489` | `takeOver` and `end`: the notice, input released, timers and capture stopped once; the menu paste's held text and waiting messages dropped. | `session::session` `take_over`, `end` | `host_session::second_hello_takes_over`, `host_session::keys_and_buttons_released_at_session_end` |
| `Sources/rapp-host/Server.swift:1490-1492` | `uptimeSeconds`. | `clock` `Clock::now` | `host_session::stats_event_every_second` |
| `Sources/rapp-host/SideConnection.swift:1-78` | A side connection: its slot and `start`. | `session::side` `SideConnection::new`, `run`, `start` | `host_session::fifth_side_connection_is_refused`, `host_session::side_connection_with_wrong_token_is_refused` |
| `Sources/rapp-host/SideConnection.swift:79-126` | `fetch` and `put`: chunks out, chunks in, the finished file named safely. | `session::side` `send_chunks`, `receive_chunks`, `handle`, `finish_put`; `filename` | `host_session::fetch_a_host_file`, `host_session::put_resumes_after_disconnect`, `host_session::hostile_names_stay_inside` |
| `Sources/rapp-host/SideConnection.swift:127-175` | `receive`, `send`, `fail`, `close`, `end`. | `session::side` `send`, `fail`, `end`, `abort`; `session::server` `side_ended` | `host_session::put_resumes_after_disconnect`, `transfers::transfer_chunks_match_swift` |
| `Sources/rapp-host/UnlockTyper.swift:1-55` | Wakes the lock screen, types the password, presses Return; every event first asks that this session is on the screen and still locked (not on Windows). | `lock` `type_unlock_password`, `password_units`; platform: `LockOps::wake`, `type_units`, `press_return` | `rules_lock::unlock_sequence_matches_swift`, `host_session::unlock_with_the_right_password` |
| `Sources/rapp-host/VisionText.swift:1-90` | On-device text recognition for state rules. | platform: `TextReader::lines` (`Parts::text`) | `state_rules::rule_detectors` |
| `Sources/rapp-host/WindowCapture.swift:1-27` | `HostError` and `FoundApp`: the fixed open-error reasons. | `platform` `OpenError` | `cli::open_error_reasons_are_fixed` |
| `Sources/rapp-host/WindowCapture.swift:28-151` | `find`, `restoreWindows` and `findDisplay`: the app and its display; a running app with no window on screen is unhidden and its frontmost minimized window restored, and asked to reopen only if nothing shows within 2 s; `quiet` launches, raises, restores and reopens nothing and gives up after 2 s. | platform: `Platform::open` (restoring is the platform's), `Platform::open_quiet` (default: refused), `TargetOps::display` | `host_session::cannot_open_reports_the_reason` |
| `Sources/rapp-host/WindowCapture.swift:152-208` | The capture's inits and its configuration. | platform: `Capture::frame` | phase D |
| `Sources/rapp-host/WindowCapture.swift:209-324` | `start`, `restart` (after an account switch, macOS only), `stop`, `setRegion`, `setStream`, `apply`, `output`. | `session::capture` `start_capture_thread`, `capture_params_changed`, `stop_capture`, `run` | `host_session::set_view_narrows_the_picture`, `host_session::capture_silence_does_not_spin`, `host_session::disconnect_mid_frame_cleans_up` |
| `Sources/rapp-host/WindowCapture.swift:325-331` | The stream's error ends the session. | `session::capture` `deliver` | `host_session::capture_error_ends_the_session` |
| `Sources/rapp-host/WindowCapture.swift:332-350` | `currentDisplays`: the displays for `list-apps` and desktop sessions. | platform: `Platform::displays`; `desktop` `ordered_displays` | `rules_windows::desktop_matches_swift` |
| `Sources/rapp-host/WindowCapture.swift:351-368` | `lockedAppDisplay`: the display an app on a locked A is shown on. | `session::session` `locked_canvas`; `lock` `locked_start_display` (platform: `Platform::locked_app_windows`) | `host_session::locked_start_announces_the_app_display`, `host_session::locked_start_without_app_windows_announces_the_main_display` |
| `Sources/rapp-host/WindowResizer.swift:1-131` | Moves and resizes the target's windows, kept on the display; un-minimizes the frontmost minimized one for `find`. | `geometry` `window_size`, `clamped_window_origin`; `session::input` `resize_window`, `move_window`; platform: `WindowOps::resize`, `move_to` | `host_session::window_commands_reach_the_platform`, `rules_windows::geometry_matches_swift` |
| `Sources/rapp-host/WindowTracker.swift:1-35` | The tracker: polls the target's windows. | `session::session` `start_window_poll` | `host_session::window_added_and_removed` |
| `Sources/rapp-host/WindowTracker.swift:36-105` | `poll`: the window table from the system list. | `session::tracker` `window_table`, `raw_for`; `wintable` (platform: `WindowOps::list`, `screen`) | `rules_windows::window_table_matches_swift`, `host_session::all_windows_closed_keeps_the_session` |
| `Sources/rapp-host/WindowTracker.swift:106-112` | `globalFrame`. | `session::tracker` `global_frame` | `rules_windows::view_region_matches_swift` |

## 2. `Sources/RappCore/`

| Swift | Status | Fixture test |
|---|---|---|
| `AppActions/AppProfile.swift` | macOS only for now (`rapp app`, plan 2026-12-12-rapp-app-commands-2-host) | - |
| `AppActions/ReplyWatch.swift` | macOS only for now (`rapp app`, plan 2026-12-12-rapp-app-commands-2-host) | - |
| `AppActions/SendTransaction.swift` | macOS only for now (`rapp app`, plan 2026-12-12-rapp-app-commands-2-host) | - |
| `AppActions/AppSteps.swift` | macOS only for now (`rapp app` 第二期, plan 2026-12-13-rapp-app-keys) | - |
| `AppActions/BoxActions.swift` | macOS only for now (`rapp app` 第二期, plan 2026-12-13-rapp-app-keys) | - |
| `AppActions/Turns.swift` | macOS only for now (`rapp app`, plan 2026-12-12-rapp-app-commands-2-host) | - |
| `AppActions/UITree.swift` | macOS only for now (`rapp app`, plan 2026-12-12-rapp-app-commands-2-host) | - |
| `AppActions/AppRequest.swift` | macOS only for now (`rapp app` 第一期, plan 2026-12-12-rapp-app-commands-a-exec; 第二期 plan 2026-12-13-rapp-app-keys): one `rapp-host app` request (ls / send / wait / read / clear / key / peek), its exit code and reply fields (plan §回话约定, §执行层的请求和回话): checks before acting (keys parsed, enter needs the owner's words), restores a minimized window only when nobody is around and puts it back, watches for the reply until done or time is up; send / clear / key / peek replies say what the box held at the end | - |
| `Clipboard.swift` | ported → `clipboard`. Its words come from `L10n.swift` since i18n S7; host-core keeps the Chinese, which is what Swift says when nothing sets `L10n.language` (the host never does) | `rules_clip::clip_rules_match_swift` |
| `L10n.swift` | not ported: the words of RappCore / RappSession for the person at a Mac or iPhone, in the app's language (i18n spec §2.2). Unset (`rapp-host`, the tests) it is Chinese, the words host-core has; translating the host's own words is for later (i18n spec §7.1) | - |
| `Console.swift` | macOS only (several accounts on one Mac, multi-account spec §4; a Windows host has `SessionDisconnected`) | - |
| `HoldGate.swift` | macOS only (input for the screen's owner, held 3 s after a possible login, and `DownTracker`: every key, button or modifier down gets its up on that screen only; follow-the-screen spec §5) | - |
| `ScreenOwner.swift` | macOS only (who is on the screen, from IOConsoleUsers; follow-the-screen spec §5) | - |
| `DataPaths.swift` | ported in part → `transfers` (`transfer_dir`), `lock` (`unlock_lock_file`); the data root itself comes from platform: `Platform::data_root` | `transfers::transfer_dir_prefers_rapp_downloads` |
| `Deflate.swift` | ported → `deflate` | `deflate::script_matches_swift` |
| `Desktop.swift` | ported → `desktop` | `rules_windows::desktop_matches_swift` |
| `FileLock.swift` | ported → `lock` (`with_unlock_lock`) | `rules_lock::two_typists_do_not_overlap` |
| `FocusPane.swift` | ported → `focus::pane` | `rules_focus::focus_pane_matches_swift` |
| `FocusTracker.swift` | ported → `focus::tracker` | `rules_focus::focus_tracker_matches_swift` |
| `FrameMark.swift` | controller only, not ported | - |
| `Geometry.swift` | ported → `geometry` | `rules_windows::geometry_matches_swift` |
| `HIDKeys.swift` | controller only, not ported | - |
| `HeldInput.swift` | ported → `input` | `rules_input::held_input_matches_swift` |
| `HitTest.swift` | ported → `hit_test` | `rules_windows::hit_test_matches_swift` |
| `HostHints.swift` | ported → `hints` | `rules_windows::hints_match_swift` |
| `InputYield.swift` | ported → `input` | `rules_input::input_yield_matches_swift` |
| `InstalledApps.swift` | macOS only for now (`list-installed`, plan 2026-12-04-rapp-installed-apps); host-core answers not supported | - |
| `MenuPaste.swift` | ported → `session::menu_paste` (titles, the hold's rules; unit tests `sf_261212_06_*` there) | `host_session::sf_261212_06_paste_item_writes_before_the_press`, `host_session::sf_261212_06_other_item_closed_menu_or_ten_seconds_write_nothing` |
| `Menus.swift` | macOS only (no menu mirror, spec §6.3) | - |
| `PacedSender.swift` | ported → `pacing` | `pacing::paced_sender_matches_swift` |
| `PathProbe.swift` | controller only, not ported | - |
| `PauseOutbox.swift` | ported → `pause` | `pacing::pause_outbox_matches_swift` |
| `PeerNames.swift` | ported → `input` (`PeerNames`) | `rules_input::peer_names_match_swift` |
| `PendingActions.swift` | controller only, not ported | - |
| `Protocol.swift` | ported → `protocol` (host half; `RemoteAddress` and the client parsers are controller only) | `protocol::every_sample_decodes_and_reencodes_identically`, `host_session::set_stream_fps_must_be_a_tier` |
| `Quantize.swift` | ported → `quantize` | `quantize::quantize_matches_swift` |
| `QueryCoalescer.swift` | ported → `query` | `rules_focus::query_rules_match_swift` |
| `QueryDeadline.swift` | ported → `query` | `rules_focus::query_rules_match_swift` |
| `SaveLadder.swift` | ported → `pacing` | `pacing::save_ladder_matches_swift` |
| `ScreenLock.swift` | ported → `lock` | `rules_lock::lock_rules_match_swift` |
| `ScrollDetect.swift` | ported → `scroll` | `tile::frames_match_swift` |
| `SendPacer.swift` | ported → `pacing` | `pacing::send_pacer_matches_swift` |
| `StateRules/Detectors.swift` | ported → `state::detectors` | `state_rules::rule_detectors` |
| `StateRules/Regions.swift` | ported → `state::regions` | `state_rules::rule_regions` |
| `StateRules/RuleImage.swift` | ported → `state::rule_image` | `state_rules::frames_match_the_swift_canvas` |
| `StateRules/RulePack.swift` | ported → `state::rule_pack` | `state_rules::rule_pack` |
| `StateRules/RuleValue.swift` | ported → `state::rule_value` | `state_rules::rule_pack` |
| `StateRules/StateEngine.swift` | ported → `state::engine` | `state_rules::state_engine` |
| `StateRules/StateTable.swift` | ported → `state::table` | `state_rules::state_table` |
| `StayAwake.swift` | ported → `lock` (`StayAwake`) | `rules_lock::lock_rules_match_swift` |
| `TileCodec.swift` | ported → `tile` (encoder; `FrameDecoder` is controller only) | `tile::frames_match_swift` |
| `Timeout.swift` | not ported: Swift's async give-up; host-core uses deadlines on its own threads (`query`, `intake::read_timeout`) | - |
| `Transfers.swift` | ported → `transfers` | `transfers::transfer_chunks_match_swift` |
| `UnlockSequence.swift` | ported → `lock` | `rules_lock::unlock_sequence_matches_swift` |
| `UpdateGate.swift` | controller only, not ported | - |
| `WeakTier.swift` | ported → `pacing` | `pacing::weak_tier_matches_swift` |
| `Windows.swift` | ported → `wintable` | `rules_windows::window_table_matches_swift` |
| `WorkerCLI.swift` | ported → `cli` (host half; no client arguments, `WorkerOutput`, `TakeoverGate` or `runsWhatItOpens`) | `cli::host_arguments_match_swift` |

## 3. Digests

`shasum -a 256` of every file under `Sources/rapp-host/` and `Sources/RappCore/`, paths from
the repository root.

```
cf4689e4656744c637e87841726b8b8579a38983ece69fb97b644411829ce2e2  Sources/rapp-host/AppAX.swift
53899148e82cc2e79b256a1c845672aa361f579770ebfa3f9d789e15ea321a3a  Sources/rapp-host/AppStateWatcher.swift
f787b134934aa20e734a22fd2a2d780dceec825daf6d25846c8378dc2addddd6  Sources/rapp-host/ClipboardWatcher.swift
681721023140e886955822aef51ed979eb75d442250de2b3e5e7269e0cd0f289  Sources/rapp-host/ConsoleWatcher.swift
d28e41f0309e501b74d6beaaf1d11c02a531f815ae3fcc6a212bde682eff7b56  Sources/rapp-host/CoverCloser.swift
4c93ab3aa1267985bdcf1a2f033f9565c1901a809fbacb50f6600b4797112f8b  Sources/rapp-host/FocusReader.swift
c40232b1371c423b44b1783b5d65d3aaf4d20e927b64ee1cc9c2afe95265688c  Sources/rapp-host/FocusSession.swift
710ee97d5778f36c9b1bd764d418ec6bc7ea0a9ddbd7e2acec47bb9b4c7cbd15  Sources/rapp-host/InputInjector.swift
e5162462bab7eeaec9f5597385f3906658e0d31988440adcd24b14537cbb1a95  Sources/rapp-host/InputSourceWatcher.swift
20461b0e0af411b68a1023637ae71e164363208f4b839f20e156edd3ed2b8abf  Sources/rapp-host/main.swift
379bde0688cbcc190732bc4ed0c81d9917421f73271b240b71ebb6e6a7f2b7b4  Sources/rapp-host/MenuBarReader.swift
bdd7d05c99b94f0ee452e6aa092e7c0be5278fc164debaf3e5befec20f55115b  Sources/rapp-host/PasteMenuItem.swift
a8b50c894db8351fa33cc0435e072fcff5e1dda25e33f7eb74b320118f56247f  Sources/rapp-host/Paster.swift
82a63a8c79efb16b949865d10079b87457e4e0e93a5cfc3dcaf4ace6e13a2077  Sources/rapp-host/PowerHold.swift
2a41393dca093ab83533c0f5d24296d5b7633d741d2dcb6e78bb0947e036fc59  Sources/rapp-host/ScreenLocker.swift
e5e8aad3e257d04d5afaac4c5f2a20cfa8b62fab969be99b0f36033b17f4e5c5  Sources/rapp-host/ScreenPoster.swift
d45467588b040bea4399e3d9ce23e8981612bb18898801062e29551e3f995524  Sources/rapp-host/SecureFocusWatcher.swift
1cf12a476edaa1e4b21cd9a1ef7648cd634d1577bd4284549ab81e14b1ae0c9d  Sources/rapp-host/Server.swift
e669f56ff9a49750a9db2e17ea1f3b08f6a251488819d851d5573f0864a3a9d3  Sources/rapp-host/SideConnection.swift
85f2f2256e62b283daddf3f896dc88fb4d4fe98f9b619b2aaa082b984fe0a375  Sources/rapp-host/UnlockTyper.swift
101af5b204f2e65498ab6a8464dae1e7ae0fa6430545e39d5b421c03ceea48de  Sources/rapp-host/VisionText.swift
2159533ace203c7fcc229eb8124997ecd5f157beb426e8a2c33cf888940ae8cb  Sources/rapp-host/WindowCapture.swift
15845c35f7b76ae89f9690c1193a570e636128dd158b28b13b1b1142aa0f813a  Sources/rapp-host/WindowResizer.swift
89ec06578c09941aca07ce1652b2784b1f4194f8a44e5c4d4bdf521cf3203f02  Sources/rapp-host/WindowTracker.swift
18a1c2a1dc57e781b3ce26d89fdcd79a091d7012cc6484591843994e87c8667e  Sources/RappCore/AppActions/AppProfile.swift
f625fae8e77ad18354f0fb3f16a998a994661f227b56649bc1cdf014b63be2b7  Sources/RappCore/AppActions/ReplyWatch.swift
4d5e367d521f01dcc6c3b160f8de96ee07182e2cc6f045111b6f1a435e5fd684  Sources/RappCore/AppActions/SendTransaction.swift
8394f3ff34792655fee300fecc2e3f64124110eb00cbda03815fdbc341b20ea0  Sources/RappCore/AppActions/AppSteps.swift
70c071352cd0f535c1a641680c26601b97a13430897f2f5df21d74852c234b99  Sources/RappCore/AppActions/BoxActions.swift
318b3b738f8f8caf8a2e062f5d79f55412dbef19adabac47908f784558f171d4  Sources/RappCore/AppActions/Turns.swift
fbd01c7adac491c760fece282733bc9210be760552f990df91ef367f8cfe0374  Sources/RappCore/AppActions/UITree.swift
2918330b434cb669ac3fe20f90f8622518f9ef2c292eb744bfb129833a2a4c2f  Sources/RappCore/AppActions/AppRequest.swift
08cad39176d52a54ebe5ca14856eb728a93f3723b3c53b09b726b284d8ec9c03  Sources/rapp-host/AppMac.swift
530a212d5dde5f315d24d586b2d168901f46509ae0cff9fd3f1eccfa83aff091  Sources/RappCore/Clipboard.swift
d2018e7982aac214030a29437273e024d2e557e25bf8bdfba09cab9cdb21693f  Sources/RappCore/L10n.swift
eace8dd21e12fed32b17e9802d4b9135b21675813948efd2ea68caf180525e77  Sources/RappCore/Console.swift
dadb12db5264f249d58ee765d8b09a838cdfb33492e2f829c8ec1a86244ba838  Sources/RappCore/DataPaths.swift
cb57dd5065c384680d8b5f86bb7a59548df3a954415d9e9c2be2e06847517e8c  Sources/RappCore/Deflate.swift
cba9cbaab2f469de0c5b3b55801b32eacb1b864f7e891874ea079d492edcb9b5  Sources/RappCore/Desktop.swift
7042bad7ec5edc60badec6676f0119b48992f7e49098f1669adb4a404adc4202  Sources/RappCore/FileLock.swift
ecc1a7139275f7845abd9b686f5d694e8498eb3b7ec416063da083dd873f4b8a  Sources/RappCore/FocusPane.swift
fcf2911285bdf8a6a7a4368172fbc1f3b0918ceef5d69c6e3a2faf3e7b34d665  Sources/RappCore/FocusTracker.swift
fb012bc24898ce4e8014d82dd7df476d6570310a1bcdd9d6b5201db799839fb7  Sources/RappCore/FrameMark.swift
dcdaa3aa3323ee4a666ba6a3a50adeceb9f03a7aafdeccc87496608c4adfa09c  Sources/RappCore/Geometry.swift
3dc72100a44a90425ba5ac91e835af34136b7027b24316a395b60adc7ffdfaa6  Sources/RappCore/HeldInput.swift
812570e9f01a8fadb28e8c4b47c378a52f8e2683067644eb1aee4442b1f1638f  Sources/RappCore/HIDKeys.swift
ad9bb2cdbaa5eda62f9ec7c14b08044e88a5f11bc345007902f18103459e6827  Sources/RappCore/HitTest.swift
e8ecdfce57fd3d43ee77aa6869437d4d963d150508bd4d144a9eb9a7a93381c3  Sources/RappCore/HoldGate.swift
32fba49a80abbf8007014c9d0ea68a641db9bfa351d3471e112cb1d817d1c8b4  Sources/RappCore/HostHints.swift
f9b666bd9889c405d148d653af4aea2f0e0afe850361f7d69d4636e881e1b24d  Sources/RappCore/InputYield.swift
b94fe91af74c3c6def90ade8d0aeec16b1068282be0dba5323365864e6562ac1  Sources/RappCore/InstalledApps.swift
36959508774400ade55399723f5a8b339a55e199a1dc97836abf0452a5e3c942  Sources/RappCore/MenuPaste.swift
0f0e840586edf1753bd0e3f6e4c8e0a0d2e0c001e10d5e65683d4deddd854b78  Sources/RappCore/Menus.swift
d64feb117f1e0bbf64b6ec725d8e81aadc7cdbbc0a9ec873e2b5872bb1c59ae9  Sources/RappCore/PacedSender.swift
11c6bcd805042536e69d62637c41f804d01ddfe2e171f111c8865a8955608192  Sources/RappCore/PathProbe.swift
b49fe86a098fe62f56ba81641fff516d3cf5ea800561389acc5d1a854b11a091  Sources/RappCore/PauseOutbox.swift
5dbbdd07ffa7212a8f26a30946b763dc83de68832e37214f3584228643778ebb  Sources/RappCore/PeerNames.swift
2821a254cb7131dda6649fbc73c89b57638392b5a525b5cfb3620cfe91d71f7e  Sources/RappCore/PendingActions.swift
35683186a592399c82114023f8e489aa8985a431ce2aa5a6229fab81ea767f88  Sources/RappCore/Protocol.swift
08ef38b430ddd249237c8636ecc9fea870a1f8ce1f728d36e45d5bcfc2c4dcff  Sources/RappCore/Quantize.swift
de52c0ca982341693ebe1435ca95c5d7adea199c03a746ba8d2a116584bef67a  Sources/RappCore/QueryCoalescer.swift
4b00a8d07d57ee3ced325bc84e64067b74eadc980be9c447c26bc1aaba33a368  Sources/RappCore/QueryDeadline.swift
780fba101898499078077582f74a283d10d98fbd5cd855a3ab5dbab22cc36d78  Sources/RappCore/SaveLadder.swift
c50c23eac02d1204fdfc959ab2f015d05cb0d636108037dee84d7e349a81ac4f  Sources/RappCore/ScreenLock.swift
077a0329a92b57960327f64f4a4272cb7fa3f4b16976edffadf2308f0a8e81ca  Sources/RappCore/ScreenOwner.swift
fdc69e9c3f4eea622cb304dec8236c72e7c45511bca5781b5c4e668a105e443d  Sources/RappCore/ScrollDetect.swift
fc9c28644fb89877d304e121b5d1356523cd85e74140da148142f35cdc0f1a00  Sources/RappCore/SendPacer.swift
2495fdabeb693f94e4098a9bf03f78b7909979d99a2bb47901580b543e43560c  Sources/RappCore/StateRules/Detectors.swift
7e6a07803bb6f87387f1a211ee1e5749199da5292945d351848c74c5e8e5e243  Sources/RappCore/StateRules/Regions.swift
0b52cf45b3ec917be446e25860ad03f2a23a222dbcd85b1cf24483034129da16  Sources/RappCore/StateRules/RuleImage.swift
125550e28c909ec49c92d186b2dbaaa13293b578e9b08a260770ec0aa8a79e5a  Sources/RappCore/StateRules/RulePack.swift
eda09c4e90d814e62031d1066f0cdfa379dc75f2a2033bac67ecb2814c549038  Sources/RappCore/StateRules/RuleValue.swift
ae529827aeee7608aa58726a3635e5d6608a07f4d17467457f1707c1e22df506  Sources/RappCore/StateRules/StateEngine.swift
75c696ee929c497248a2e7e1e47afa82b7caf18a234e3a7e144800dc5bb8ca46  Sources/RappCore/StateRules/StateTable.swift
fb20313e0c23472bea8a500b8ae32f99628b702b838ea1504d6b9c022f5c3c63  Sources/RappCore/StayAwake.swift
6885204c71b13cc69d3444f86a489286a578a77ee3d123750ecb71daec3548f1  Sources/RappCore/TileCodec.swift
38f814922111db6bf0baeae6c23df93d22311a451bc6e68afceca69805661bf3  Sources/RappCore/Timeout.swift
10846fe7631fe1c6071b0e783d1d3429e4d0ef4318130bf4c0604a42c865fb67  Sources/RappCore/Transfers.swift
7bd5b9510fd314eab121303bfb8c15634604b43b991b79d77b9bb6078978b80c  Sources/RappCore/UnlockSequence.swift
a47cf139680513718a6f91b8b14276abd7056d0365341143283a3da97747ae81  Sources/RappCore/UpdateGate.swift
d2126e63ff027ae07e4fd7478d5d5995600d13d59068ef432760c6a7df6d59b0  Sources/RappCore/WeakTier.swift
855302a591d6b0c5b89869de0d249f8e48fb51fcbf875945152ddd545844fe9f  Sources/RappCore/Windows.swift
0680cba5b04660b206f3fc0b6dd9ac23c71ad120322ed6031adaca90c68de8ca  Sources/RappCore/WorkerCLI.swift
```

## 4. Not byte-exact

Each entry: what differs from Swift, why, and the weaker check that stands in.

- **Text recognition (`VisionText.swift`).** The recogniser is the platform's (spec §6.8,
  probe H7), so its lines cannot match Vision's. Check: the detectors are fixture-tested with
  scripted lines (`state_rules::rule_detectors`); the reader itself is phase D's.
- **The display an app on a locked A is shown on (`WindowCapture.swift:351-368`).** Swift
  asks the window server for the app's windows; host-core asks the platform
  (`Platform::locked_app_windows`) and applies the same `locked_start_display`. A platform that
  cannot list windows while locked answers `None`, and the session shows the main display, as
  Swift does when the app lists no usable window. Check:
  `host_session::locked_start_announces_the_app_display`,
  `host_session::locked_start_without_app_windows_announces_the_main_display`.
- **Staying awake (`PowerHold.swift`).** Swift's session holds an IOKit assertion through
  `StayAwake`, begun at a valid hello and ended at the end. host-core does the same with
  `lock::StayAwake` around `LockOps::stay_awake(true/false)` on a lock handle the session keeps
  for this alone, and writes PowerHold's three lines ("keeping A awake while the session is
  open", "A may idle again", and on a refusal "could not keep A awake (<reason>)", where Swift
  writes "IOKit <code>" and the platform writes its own reason). The keep-alive itself, IOKit's
  assertion and the 30 s user-activity tick, is the platform's. Check:
  `host_session::stay_awake_spans_the_session`, `host_session::a_refused_hello_never_holds_a_awake`,
  `host_session::a_refused_stay_awake_is_logged_and_never_released`.
- **The `[focus]` log line (`FocusSession.swift:122-155`).** Swift writes the accessibility
  roles of the start control and of the picked layer (`start=AXTextArea picked=AXScrollArea`)
  and `depth=` the layers the reader walked. `ControlOps::focus_chain` answers rects only, so
  host-core writes `start=-`, `picked=depth<n>` (the picked layer's index) and `depth=` the
  chain's length (0 for a miss the reader answered). Only this debug line differs: the panel
  picked and the `focusRegion` sent are the same. A platform that wants the roles in the line
  must add them to `focus_chain`'s answer (phase D). Check: `rules_focus::focus_pane_matches_swift`
  holds the pick to Swift's; the line itself has no check.
- **The locale the state rules see (`AppStateWatcher.swift:66`).** Swift passes
  `Locale.preferredLanguages.first ?? "en"`. host-core has no OS call for it, so it reads
  `RAPP_LOCALE` and falls back to `"en"` (`session::hints::rule_locale`). On a Windows host
  whose language is not English, a pack that matches on `locale` sees `en` unless the
  platform's launcher sets `RAPP_LOCALE` (phase D: from `GetUserPreferredUILanguages`, in the
  BCP 47 form Swift gives, e.g. `zh-Hans-CN`). Check: `state_rules::state_engine` covers
  matching on a given locale; where it comes from has no check.
- **The focus region in the session test.** `host_session::focus_region_after_click` checks
  the `focusRegion` the session sends against the panel the fake's chain draws, within 8
  points on each edge, not against a value from `focus-pane.json`: the fake's window and chain
  are not one of the fixture's cases. The pane rules themselves are held to Swift value for
  value by `rules_focus::focus_pane_matches_swift` and `rules_focus::focus_tracker_matches_swift`;
  the session test checks the wiring (click, query, rounding into canvas points, send).
- **Why an input source switch failed (fb-win-ime).** Swift writes only "could not select input
  source <name>". host-core adds the platform's reason after a colon when it gives one
  (`InputSourceOps::last_failure`; Windows names the failed step, the error code and the front
  window's class), and writes "input source still <id> 0.3 s after selecting <name>" when the
  platform said yes but A never got there, once while the same miss repeats. Log lines only:
  what B is sent is unchanged. Check: `host_session::a_failed_english_switch_says_why`,
  `host_session::an_english_switch_that_does_not_take_is_logged_once`.
- **Typing after the session ended.** Swift's typing loop asks only the screen's lock state;
  host-core's also stops once the session is gone (plan B Review Focus 2). Check:
  `host_session::disconnect_while_typing_frees_the_lock`.

## 5. B 段交接 (what phase D must know)

Plan B Task 20 step 5 puts this on the probe-results page, which does not exist yet
(`docs/superpowers/specs/2026-11-26-rapp-windows-probe-results.md`); it lives here until
then. On the Mac (2026-11-27) host-core and testkit compile, every fixture test passes, the
session and service tests pass, and clippy `-D warnings` is clean; nothing has run on Windows
yet. The draft's history is in `docs/superpowers/plans/notes/2026-11-26-windows-b3-draft-notes.md`.

**The interface.** [`src/platform.rs`](src/platform.rs) is the final one. Read it there; it
is not copied here.

**What `FakePlatform` does that a real platform must also do** (`rust/testkit/src/fake_platform.rs`;
the session tests depend on each):

- `open`: starts an app that is not running; an unknown app id is `OpenError::NotFound(id)`,
  an unknown display `NotFound("desktop:<id>")`. The four "no picture" reasons (`NoDisplay`,
  `SessionDisconnected`, `NotInteractive`, `OtherUser`) also show in `permissions().error`,
  with `screen_recording` false; other failures do not.
- `Capture::frame`: waits at most `wait` and answers `Ok(None)` when nothing changed;
  otherwise a frame of `round(region × density)` pixels (at least 1 x 1) with
  `bytes_per_row` ≥ `width * 4`. `Err` only when it cannot recover: the session ends on it.
- `TargetOps::activate` returns false, and nothing comes to the front, while A is locked or
  another app keeps the front; `frontmost` tells the truth. The paste path waits on it (10
  tries, 50 ms apart) and answers "screen locked" or "target not frontmost"; a copy is not
  announced while the target is not frontmost.
- `WindowOps::list` is front to back, `foreground` only on the frontmost window, and `raise`
  reorders it. `screen` leaves out minimized windows and includes other apps' windows with
  their pid (the cover and hit tests use them). Rects and points are global points.
  `opened_app` reports each newly opened app once.
- Scroll: a wheel turn moves the content on the next frames (the fake shifts its pattern by
  `-dy × scale` pixels); the scroll detector must be able to see it.
- `InputOps::text` gets UTF-16 units in the chunks host-core cuts (at most 20) and must type
  them as given. `blocked_by` answers `Some("elevated")` over a higher-privilege window.
- `InputSourceOps::select` / `select_english` return false when there is no such source;
  `current` is one of `list`.
- `ClipboardOps::change_count` goes up on every write and restore and on anyone else's copy;
  `write` and `restore` return the new count; `snapshot` then `restore` gives back the same
  contents; `read` marks a password manager's copy `concealed`.
- `ControlOps::keyboard_changed` is true once per change, not while it stays changed;
  `focus_chain` keeps to its deadline; `close_cover` only closes a regular app's window.
- `LockOps`: `locked` is the real lock screen; `lock()` answers `None` once the call is made
  and A locks within 2 s; units typed while A is not locked do nothing; Return after the right
  password unlocks; `can_unlock` false makes the session answer `ScreenLocked(true)`.
  `stay_awake(on/off)` is per handle: the session keeps its own handle for it (its target's
  lock handle is replaced when the target opens), so `off` on one handle must not drop
  another handle's hold.
- `locked_app_windows` answers `None` when the app is not running or its windows cannot be
  listed while A is locked.
- Nothing logs typed text, passwords or clipboard contents, only their length.

**The deflate backend.** `libz-sys` 1.x with `default-features = false, features = ["static",
"stock-zlib"]` (`Cargo.toml`): stock zlib built from its bundled C sources. `stock-zlib` keeps
it stock even if another crate in the workspace turns on `libz-sys/zlib-ng`, whose output
differs. Probe C1 (Mac arm64, 2026-11-27) found it byte-identical to the Swift host's Apple
zlib, and `deflate::script_matches_swift` holds it to `deflate.bin`; on Windows x64 that
test is the proof. Building it on Windows needs a C compiler, the MSVC build tools' `cl.exe`
(the "Desktop development with C++" workload). Only `src/deflate.rs` names the crate.

**Swift's string and number details, as host-core matches them.** A platform that hands
host-core text or numbers gets the same answers as the Swift host only through these; do not
replace them with the obvious Rust call:

- strings compare by canonical equivalence (NFC through `icu_normalizer`) and split into
  grapheme clusters (`unicode-segmentation`), as Swift's `String` does;
- decoded UTF-8 drops one leading BOM, as `String(decoding:as:)` through Foundation does;
- names sort as `localizedStandardCompare` does, case-only ties included;
- JSON doubles parse exactly (`serde_json` `float_roundtrip`), as `JSONSerialization` does.

**Not byte-exact.** Every entry of part 4: text recognition (`VisionText.swift`), the display
an app on a locked A is shown on (`WindowCapture.swift:351-368`), staying awake
(`PowerHold.swift`, the refusal reason is the platform's), the roles and depth in the
`[focus]` log line, the locale the state rules see (`RAPP_LOCALE`, else `en`), the session
test's 8-point check of the focus region, and typing that also stops when the session ends.
