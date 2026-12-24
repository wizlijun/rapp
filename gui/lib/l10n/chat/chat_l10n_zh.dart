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

  @override
  String get everyoneTitle => '大群';

  @override
  String everyoneOnDuty(int n) {
    return '$n 位在岗 · 一句只送一位';
  }

  @override
  String everyoneTakesIt(String name) {
    return '没点名 · $name 接话';
  }

  @override
  String get everyoneInCharge => '负责';

  @override
  String everyoneSaidTo(String from, String to) {
    return '$from 对 $to';
  }

  @override
  String get everyoneNote => '建议';

  @override
  String everyoneWaits(String name) {
    return '$name 等你';
  }

  @override
  String everyoneAnswering(String name, String ask) {
    return '你在回答 $name：$ask';
  }

  @override
  String everyoneOffline(String name, String device) {
    return '看不到 $name：$device 连不上';
  }

  @override
  String get everyoneNoNotes => '没有中心服务，这里没有建议';

  @override
  String everyoneUnknownName(String name) {
    return '没有叫 $name 的 Host';
  }

  @override
  String get everyoneNoLead => '还没有接话的人。用 @ 点一位';

  @override
  String everyonePair(String a, String b) {
    return '只看 $a 和 $b 之间说的';
  }
}
