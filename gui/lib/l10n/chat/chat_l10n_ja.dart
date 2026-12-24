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

  @override
  String get everyoneTitle => '全員';

  @override
  String everyoneOnDuty(int n) {
    return '$n 人が在席 · 1 件ずつ 1 人に送ります';
  }

  @override
  String everyoneTakesIt(String name) {
    return '名指しなし · $name が受けます';
  }

  @override
  String get everyoneInCharge => '担当';

  @override
  String everyoneSaidTo(String from, String to) {
    return '$from → $to';
  }

  @override
  String get everyoneNote => '提案';

  @override
  String everyoneWaits(String name) {
    return '$name があなたを待っています';
  }

  @override
  String everyoneAnswering(String name, String ask) {
    return '$name に回答中：$ask';
  }

  @override
  String everyoneOffline(String name, String device) {
    return '$name は表示できません：$device に接続できません';
  }

  @override
  String get everyoneNoNotes => 'センターサービスがないため、提案は表示されません';

  @override
  String everyoneUnknownName(String name) {
    return '$name という Host はいません';
  }

  @override
  String get everyoneNoLead => 'まだ受け手がいません。@ で Host を指名してください';

  @override
  String everyonePair(String a, String b) {
    return '$a と $b のやりとりだけ';
  }
}
