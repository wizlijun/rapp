// Words made outside a widget follow the language the user picked (i18n spec §2.1): MainState.setLanguage calls
// noteLanguage, and every slice's "now" words read currentLanguage each time, never a copy kept from the start.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/idle.dart';
import 'package:rapp/app_lock/lock_screen.dart';
import 'package:rapp/app_lock/wipe_flow.dart';
import 'package:rapp/l10n/embed/embed_words.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/pages/pages_l10n.dart';
import 'package:rapp/l10n/pages/pages_now.dart';
import 'package:rapp/l10n/phone/phone_now.dart';
import 'package:rapp/l10n/root/root_now.dart';
import 'package:rapp/l10n/ui_a/ui_a_l10n.dart';
import 'package:rapp/l10n/ui_m/ui_m_words.dart';
import 'package:rapp/pages/local_section.dart';
import 'package:rapp/pages/rename_device.dart';
import 'package:rapp/pages/trust_page.dart';
import 'package:rapp/phone/hold_button.dart';
import 'package:rapp/ui/components_source.dart';
import 'package:rapp/ui/main_state.dart';

void main() {
  for (final l in [AppLanguage.en, AppLanguage.ja]) {
    test('picked ${l.name}: every slice\'s words outside a widget follow it', () {
      noteLanguage(l);
      expect(currentLanguage, l);
      expect(rootNow.localeName, l.name);
      expect(uiMNow.localeName, l.name);
      expect(phoneWordsNow.localeName, l.name);
      expect(embedNow.localeName, l.name);
      expect(pagesNow.localeName, l.name);

      final pages = lookupPagesL10n(l.locale);
      expect(trustNote, pages.trustNote);
      expect(nameRuleText, pages.renameNameRule);
      expect(multiAccountNotice, pages.localMultiAccount);
      expect(hubStuckText, pages.lockScreenHubStuck);
      expect(forgotWipeText, pages.wipeForgotBody);
      expect(idleNoticeText(5), pages.idleNotice(5));
      expect(holdConfirmLabel, phoneWordsNow.holdConfirm);
      expect(unnamedHereWord, lookupUiAL10n(l.locale).componentsSourceUnnamedHere);
      expect(deviceOfflineWord, uiMNow.msDeviceOffline);
    });
  }

  test('back to Chinese: the same getters give Chinese again', () {
    noteLanguage(AppLanguage.en);
    expect(nameRuleText, isNot(contains('名字')));
    noteLanguage(AppLanguage.zh);
    expect(nameRuleText, lookupPagesL10n(AppLanguage.zh.locale).renameNameRule);
    expect(trustNote, lookupPagesL10n(AppLanguage.zh.locale).trustNote);
  });
}
