// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'chat_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class ChatL10nJa extends ChatL10n {
  ChatL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get metricNotLinked => '未接続';

  @override
  String get metricJustNow => 'たった今';

  @override
  String metricMinutesAgo(int n) {
    return '$n 分前';
  }

  @override
  String metricHoursAgo(int n) {
    return '$n 時間前';
  }

  @override
  String metricDaysAgo(int n) {
    return '$n 日前';
  }

  @override
  String metricLeft(String abbr, int value) {
    return '$abbr 残り $value';
  }
}
