// The phone slice's words outside a widget (i18n spec §2.1): models and controllers that have no BuildContext.
// Inside a widget use `context.phoneWords` (words.dart).
import '../language.dart';
import 'phone_l10n.dart';

/// The phone slice's words in the language the app showed last ([currentLanguage]).
PhoneL10n get phoneWordsNow => lookupPhoneL10n(currentLanguage.locale);
