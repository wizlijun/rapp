// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'chat_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class ChatL10nZh extends ChatL10n {
  ChatL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get metricNotLinked => '还没接入';

  @override
  String get metricJustNow => '刚才';

  @override
  String metricMinutesAgo(int n) {
    return '$n 分钟前';
  }

  @override
  String metricHoursAgo(int n) {
    return '$n 小时前';
  }

  @override
  String metricDaysAgo(int n) {
    return '$n 天前';
  }

  @override
  String metricLeft(String abbr, int value) {
    return '$abbr 还剩 $value';
  }
}
