// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'chat_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class ChatL10nEn extends ChatL10n {
  ChatL10nEn([String locale = 'en']) : super(locale);

  @override
  String get metricNotLinked => 'Not connected yet';

  @override
  String get metricJustNow => 'Just now';

  @override
  String metricMinutesAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n min ago',
      one: '1 min ago',
    );
    return '$_temp0';
  }

  @override
  String metricHoursAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n hr ago',
      one: '1 hr ago',
    );
    return '$_temp0';
  }

  @override
  String metricDaysAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n days ago',
      one: '1 day ago',
    );
    return '$_temp0';
  }

  @override
  String metricLeft(String abbr, int value) {
    return '$abbr: $value left';
  }

  @override
  String get everyoneTitle => 'Everyone';

  @override
  String everyoneOnDuty(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n Hosts on duty',
      one: '1 Host on duty',
    );
    return '$_temp0 · each line goes to one';
  }

  @override
  String everyoneTakesIt(String name) {
    return 'No name · $name takes it';
  }

  @override
  String get everyoneInCharge => 'In charge';

  @override
  String everyoneSaidTo(String from, String to) {
    return '$from to $to';
  }

  @override
  String get everyoneNote => 'Suggestion';

  @override
  String everyoneWaits(String name) {
    return '$name needs you';
  }

  @override
  String everyoneAnswering(String name, String ask) {
    return 'You are answering $name: $ask';
  }

  @override
  String everyoneOffline(String name, String device) {
    return 'Can’t see $name: $device is offline';
  }

  @override
  String get everyoneNoNotes => 'No center service, so no suggestions here';

  @override
  String everyoneUnknownName(String name) {
    return 'No Host is called $name';
  }

  @override
  String get everyoneNoLead => 'Nobody takes unnamed lines yet. Name a Host with @';

  @override
  String everyonePair(String a, String b) {
    return 'Only what $a and $b said to each other';
  }
}
