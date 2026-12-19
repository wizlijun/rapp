// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'common_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class CommonL10nEn extends CommonL10n {
  CommonL10nEn([String locale = 'en']) : super(locale);

  @override
  String get language => 'Language';

  @override
  String get languageSystem => 'Same as system';

  @override
  String get globalSettings => 'App settings';

  @override
  String get settings => 'Settings';

  @override
  String get cancel => 'Cancel';

  @override
  String get close => 'Close';

  @override
  String get copy => 'Copy';

  @override
  String get copied => 'Copied';

  @override
  String get hide => 'Hide';

  @override
  String failed(String error) {
    return 'Failed: $error';
  }

  @override
  String get needsYou => 'Needs you';

  @override
  String get allowOnce => 'Allow once';

  @override
  String get deny => 'Deny';

  @override
  String get alwaysAllow => 'Always allow';

  @override
  String languageNow(String language) {
    return 'Language: $language';
  }
}
