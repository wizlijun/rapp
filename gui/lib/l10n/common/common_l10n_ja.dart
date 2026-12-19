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

  @override
  String get save => '保存';

  @override
  String get saved => '保存しました';

  @override
  String get ok => 'OK';

  @override
  String get retry => '再試行';

  @override
  String get tryAgain => 'もう一度試す';

  @override
  String get next => '次へ';

  @override
  String get back => '戻る';

  @override
  String get delete => '削除';

  @override
  String get edit => '編集';

  @override
  String get refresh => '更新';

  @override
  String get loading => '読み込み中…';

  @override
  String get done => '完了';

  @override
  String get online => 'オンライン';

  @override
  String get offline => 'オフライン';

  @override
  String get quit => '終了';

  @override
  String get paste => '貼り付け';

  @override
  String get more => 'もっと見る';

  @override
  String get send => '送信';

  @override
  String get gotIt => '了解';

  @override
  String get openSystemSettings => 'システム設定を開く';

  @override
  String get thisDevice => 'このデバイス';

  @override
  String get reconnect => '再接続';

  @override
  String get disconnect => '切断';

  @override
  String get share => '共有';

  @override
  String get restoreDefaults => 'デフォルトに戻す';

  @override
  String get notSet => '未設定';

  @override
  String get later => 'あとで';

  @override
  String get install => 'インストール';

  @override
  String get unknown => '不明';

  @override
  String get connecting => '接続しています';

  @override
  String get open => '開く';

  @override
  String get newItem => '新規';

  @override
  String get allow => '許可';
}
