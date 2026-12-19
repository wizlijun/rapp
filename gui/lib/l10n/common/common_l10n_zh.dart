// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'common_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class CommonL10nZh extends CommonL10n {
  CommonL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get language => '语言';

  @override
  String get languageSystem => '跟随系统';

  @override
  String get globalSettings => '全局设置';

  @override
  String get settings => '设置';

  @override
  String get cancel => '取消';

  @override
  String get close => '关闭';

  @override
  String get copy => '复制';

  @override
  String get copied => '已复制';

  @override
  String get hide => '收起';

  @override
  String failed(String error) {
    return '失败：$error';
  }

  @override
  String get needsYou => '需要你';

  @override
  String get allowOnce => '允许这一次';

  @override
  String get deny => '拒绝';

  @override
  String get alwaysAllow => '总是允许';

  @override
  String languageNow(String language) {
    return '语言：$language';
  }
}
