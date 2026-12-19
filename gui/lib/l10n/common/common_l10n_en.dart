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

  @override
  String get save => 'Save';

  @override
  String get saved => 'Saved';

  @override
  String get ok => 'OK';

  @override
  String get retry => 'Retry';

  @override
  String get tryAgain => 'Try again';

  @override
  String get next => 'Next';

  @override
  String get back => 'Back';

  @override
  String get delete => 'Delete';

  @override
  String get edit => 'Edit';

  @override
  String get refresh => 'Refresh';

  @override
  String get loading => 'Loading…';

  @override
  String get done => 'Done';

  @override
  String get online => 'Online';

  @override
  String get offline => 'Offline';

  @override
  String get quit => 'Quit';

  @override
  String get paste => 'Paste';

  @override
  String get more => 'More';

  @override
  String get send => 'Send';

  @override
  String get gotIt => 'Got it';

  @override
  String get openSystemSettings => 'Open System Settings';

  @override
  String get thisDevice => 'This device';

  @override
  String get reconnect => 'Reconnect';

  @override
  String get disconnect => 'Disconnect';

  @override
  String get share => 'Share';

  @override
  String get restoreDefaults => 'Restore defaults';

  @override
  String get notSet => 'Not set';

  @override
  String get later => 'Later';

  @override
  String get install => 'Install';

  @override
  String get unknown => 'Unknown';

  @override
  String get connecting => 'Connecting';

  @override
  String get open => 'Open';

  @override
  String get newItem => 'New';

  @override
  String get allow => 'Allow';
}
