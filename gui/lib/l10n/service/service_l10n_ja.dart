// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'service_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class ServiceL10nJa extends ServiceL10n {
  ServiceL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get serviceBusy => '処理中です。少ししてからもう一度お試しください。';

  @override
  String get serviceJoin => '；';
}
