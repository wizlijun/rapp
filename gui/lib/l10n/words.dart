// Every slice's words from a BuildContext (i18n spec §2.1): `context.uiAWords.firstRunAddDevice`.
//
// Under an app without the delegates (most widget tests pump a bare MaterialApp) these fall back to Chinese, so a test
// that looks for the Chinese words keeps passing; the app itself always has them (l10nDelegates). Words made outside a
// widget take [currentLanguage]: `lookupUiAL10n(currentLanguage.locale)`.
//
// Written once for all slices; a slice only edits the ARB files in its own directory.
import 'package:flutter/widgets.dart';

import 'chat/chat_l10n.dart';
import 'common/common_l10n.dart';
import 'embed/embed_l10n.dart';
import 'pages/pages_l10n.dart';
import 'phone/phone_l10n.dart';
import 'root/root_l10n.dart';
import 'service/service_l10n.dart';
import 'ui_a/ui_a_l10n.dart';
import 'ui_m/ui_m_l10n.dart';

const _fallback = Locale('zh');

extension Words on BuildContext {
  CommonL10n get commonWords => Localizations.of<CommonL10n>(this, CommonL10n) ?? lookupCommonL10n(_fallback);
  UiAL10n get uiAWords => Localizations.of<UiAL10n>(this, UiAL10n) ?? lookupUiAL10n(_fallback);
  UiML10n get uiMWords => Localizations.of<UiML10n>(this, UiML10n) ?? lookupUiML10n(_fallback);
  RootL10n get rootWords => Localizations.of<RootL10n>(this, RootL10n) ?? lookupRootL10n(_fallback);
  PagesL10n get pagesWords => Localizations.of<PagesL10n>(this, PagesL10n) ?? lookupPagesL10n(_fallback);
  EmbedL10n get embedWords => Localizations.of<EmbedL10n>(this, EmbedL10n) ?? lookupEmbedL10n(_fallback);
  PhoneL10n get phoneWords => Localizations.of<PhoneL10n>(this, PhoneL10n) ?? lookupPhoneL10n(_fallback);
  ChatL10n get chatWords => Localizations.of<ChatL10n>(this, ChatL10n) ?? lookupChatL10n(_fallback);
  ServiceL10n get serviceWords => Localizations.of<ServiceL10n>(this, ServiceL10n) ?? lookupServiceL10n(_fallback);
}
