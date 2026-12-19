// The service's words in the app's language (i18n spec §2.3): the service sends a `code` that never changes with
// the language (and `args` to fill it in) next to its own Chinese words; the app says the code in its language, or
// shows the words for a code it does not know yet (an older or newer service). Each area keeps its codes in its own
// file (comp_words.dart …); this one asks them all.
import 'package:flutter/widgets.dart';

import '../../service_client.dart' show ServiceException;
import '../language.dart';
import '../words.dart';
import 'comp_words.dart';
import 'gate_words.dart';
import 'host_words.dart';
import 'lock_words.dart';
import 'service_args.dart';
import 'service_l10n.dart';
import 'svc_words.dart';
import 'update_words.dart';

/// [e] in the app's language.
String serviceFailure(BuildContext context, ServiceException e) => serviceWord(context.serviceWords, e.code, e.args) ?? e.said;

/// [code] filled with [args] in [w]'s language; null for none or a code this app does not know.
String? serviceWord(ServiceL10n w, String? code, Map<String, Object?> args) {
  if (code == null || code.isEmpty) return null;
  if (code == 'busy') return w.serviceBusy;
  return compWord(w, code, args) ??
      hostWord(w, code, args) ??
      svcWord(w, code, args) ??
      updateWord(w, code, args) ??
      gateWord(w, code, args) ??
      lockWord(w, code, args);
}

/// [serviceWord] in the language the app shows now ([currentLanguage]), for words made outside a widget.
String? serviceWordNow(String? code, Map<String, Object?> args) =>
    serviceWord(lookupServiceL10n(currentLanguage.locale), code, args);

/// A list of `{code, args}` (`reason_codes` …) as one text, the parts joined the way [w]'s language joins them; null
/// when it is empty, not a list, or has a part this app does not know.
String? serviceWordsOf(ServiceL10n w, Object? codes) {
  if (codes is! List || codes.isEmpty) return null;
  final parts = <String>[];
  for (final c in codes) {
    if (c is! Map) return null;
    final code = c['code'];
    final said = serviceWord(w, code is String ? code : null, argsOf(c['args']));
    if (said == null) return null;
    parts.add(said);
  }
  return parts.join(w.serviceJoin);
}

/// [serviceWordsOf] in the language the app shows now.
String? serviceWordsNow(Object? codes) => serviceWordsOf(lookupServiceL10n(currentLanguage.locale), codes);
