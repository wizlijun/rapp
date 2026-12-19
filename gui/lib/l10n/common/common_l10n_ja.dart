// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'common_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class CommonL10nJa extends CommonL10n {
  CommonL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get language => '言語';

  @override
  String get languageSystem => 'システムに合わせる';

  @override
  String get globalSettings => 'アプリの設定';

  @override
  String get settings => '設定';

  @override
  String get cancel => 'キャンセル';

  @override
  String get close => '閉じる';

  @override
  String get copy => 'コピー';

  @override
  String get copied => 'コピーしました';

  @override
  String get hide => '折りたたむ';

  @override
  String failed(String error) {
    return '失敗しました：$error';
  }

  @override
  String get needsYou => '要対応';

  @override
  String get allowOnce => '今回だけ許可';

  @override
  String get deny => '拒否';

  @override
  String get alwaysAllow => '常に許可';

  @override
  String languageNow(String language) {
    return '言語：$language';
  }
}
