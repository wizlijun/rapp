// S5's words made outside a widget (i18n spec §2.1): a model, a port or a top-level helper has no BuildContext, so it
// reads the language the app showed last ([currentLanguage]). Inside a widget use `context.embedWords`.
import '../common/common_l10n.dart';
import '../language.dart';
import 'embed_l10n.dart';

/// S5's words in the app's current language.
EmbedL10n get embedNow => lookupEmbedL10n(currentLanguage.locale);

/// The shared words (Cancel, Copied…) in the app's current language.
CommonL10n get commonNow => lookupCommonL10n(currentLanguage.locale);
