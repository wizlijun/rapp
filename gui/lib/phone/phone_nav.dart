/// Where the phone shell is. Leaving home (enter, open) clears [cameFrom]; the fold sets it after.
library;

import 'package:flutter/foundation.dart';

import '../android_update.dart';
import '../ui/main_state.dart';
import 'assistant_store.dart';
import 'form.dart' show FormChoice;
import 'replies.dart';

enum PhoneView { home, session, devices, settings, assistant, files, chat }

/// What the Android back key does on the phone, one layer per press: the writing panel of the session first, then
/// back to the home page, then the app goes to the back. Menus and sheets are Navigator routes and pop before this.
enum PhoneBack { closeComposer, home, toSystem }

PhoneBack phoneBackStep({required PhoneView now, required bool composer}) {
  if (now == PhoneView.session && composer) return PhoneBack.closeComposer;
  if (now != PhoneView.home) return PhoneBack.home;
  return PhoneBack.toSystem;
}

class PhoneNav extends ChangeNotifier {
  /// [send]: a test hook for the replies' sender; null sends through the hub.
  PhoneNav(this.state, {ReplySender? send, this.update}) : _send = send; // ignore: prefer_initializing_formals
  final ReplySender? _send;
  final MainState state;

  /// The manual phone/pad choice; it outlives a form switch.
  final FormChoice form = FormChoice();

  /// Android's in-app updater: 设置 shows its 版本与升级 and the 「设置」 row of the sheet its dot. Null elsewhere.
  final AndroidUpdate? update;

  /// The replies sent from phone cards, and their outcome words (they outlive a form switch).
  late final PhoneReplies replies = PhoneReplies(state, send: _send);

  /// The notes of the 助理, on this phone only. One per nav, so they outlive a form switch.
  late final AssistantStore assistant = AssistantStore(state.data.localDir);

  /// Words said on the home page that did not go (or that 「编辑」 asked to see first), and why: the 聊天 list opens the
  /// group chat with them in its input (spec §7.3: the group's rules, never kept on the phone without a word).
  ({String text, String? why})? everyoneDraft;

  PhoneView _now = PhoneView.home;
  PhoneView get now => _now;

  String? cameFrom;
  String? entered;
  final Set<String> gotIt = {};

  /// Words for the draft of the session the user is about to go into (a spoken reply they chose to 编辑).
  ({String key, String text})? pendingDraft;

  /// Into a session ("会话里面").
  void enter(String key) {
    state.select(key);
    state.setPhone(form: true, inSession: true);
    final d = pendingDraft;
    pendingDraft = null;
    final rs = state.currentRemote;
    if (d != null && d.key == key && rs != null) {
      rs.composer.keep(d.text);
      rs.composer.open = true;
    }
    entered = key;
    cameFrom = null;
    _from = null;
    _now = PhoneView.session;
    notifyListeners();
  }

  void home() {
    pendingDraft = null;
    state.setPhone(form: true, inSession: false);
    cameFrom = null;
    _from = null;
    _now = PhoneView.home;
    notifyListeners();
  }

  /// The page [open] was asked from, where [back] goes; null: the home.
  PhoneView? _from;

  /// One of the pages of the bottom sheet; [from]: the page it was opened from (the 聊天 list's row to the 助理's notes), where
  /// its back goes.
  void open(PhoneView v, {PhoneView? from}) {
    pendingDraft = null;
    cameFrom = null;
    _from = from;
    _now = v;
    notifyListeners();
  }

  /// Back from a page: to the page it was opened from, else the home.
  void back() {
    final f = _from;
    if (f == null || f == _now) return home();
    open(f);
  }
}
