// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'service_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class ServiceL10nEn extends ServiceL10n {
  ServiceL10nEn([String locale = 'en']) : super(locale);

  @override
  String get serviceBusy => 'Busy right now. Try again in a moment.';

  @override
  String get serviceJoin => '; ';
}
