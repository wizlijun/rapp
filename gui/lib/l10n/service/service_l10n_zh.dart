// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'service_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class ServiceL10nZh extends ServiceL10n {
  ServiceL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get serviceBusy => '正在忙，请稍后再试';

  @override
  String get serviceJoin => '；';
}
