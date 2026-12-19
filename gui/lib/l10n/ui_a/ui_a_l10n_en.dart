// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_a_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class UiAL10nEn extends UiAL10n {
  UiAL10nEn([String locale = 'en']) : super(locale);

  @override
  String get firstRunConnectable => 'Let other devices connect to this computer';

  @override
  String get firstRunAddDevice => 'Add your other device';

  @override
  String get firstRunFirstTerm => 'Open your first terminal';

  @override
  String firstRunDone(int devices, int terms) {
    String _temp0 = intl.Intl.pluralLogic(
      devices,
      locale: localeName,
      other: '$devices devices',
      one: '1 device',
    );
    String _temp1 = intl.Intl.pluralLogic(
      terms,
      locale: localeName,
      other: '$terms terminals',
      one: '1 terminal',
    );
    return 'All set: $_temp0 connected, $_temp1 opened';
  }

  @override
  String get firstRunAway => 'Want to connect away from this Wi-Fi?';

  @override
  String get firstRunTermHow => 'On your phone, tap this computer’s “Terminals”, then “New”';

  @override
  String get firstRunOpenSettings => 'Open System Settings';

  @override
  String get firstRunGrantNote => 'This turns into ✓ once you allow it';

  @override
  String get firstRunScan => 'Scan this with rApp on your phone';

  @override
  String get firstRunScanNote => 'It works like a password. Don’t let anyone photograph it.';

  @override
  String get firstRunShowQr => 'Show QR code';

  @override
  String get firstRunCopy => 'Copy connect string';

  @override
  String get firstRunPasteNote => 'Is the other one a computer? Paste it in its “Add device”.';
}
