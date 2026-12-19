// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_a_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class UiAL10nJa extends UiAL10n {
  UiAL10nJa([String locale = 'ja']) : super(locale);

  @override
  String get firstRunConnectable => 'このコンピューターに接続できるようにする';

  @override
  String get firstRunAddDevice => 'もう 1 台のデバイスを追加';

  @override
  String get firstRunFirstTerm => '最初のターミナルを開く';

  @override
  String firstRunDone(int devices, int terms) {
    return '準備完了：$devices 台のデバイスを接続、$terms 個のターミナルを起動';
  }

  @override
  String get firstRunAway => 'Wi-Fi の外からも接続したいですか？';

  @override
  String get firstRunTermHow => 'スマホでこのコンピューターの「ターミナル」をタップし、「新規」をタップ';

  @override
  String get firstRunOpenSettings => 'システム設定を開く';

  @override
  String get firstRunGrantNote => '許可すると、ここが自動で ✓ になります';

  @override
  String get firstRunScan => 'スマホの rApp でスキャン';

  @override
  String get firstRunScanNote => 'パスワードと同じです。人に撮られないように。';

  @override
  String get firstRunShowQr => 'QR コードを表示';

  @override
  String get firstRunCopy => '接続文字列をコピー';

  @override
  String get firstRunPasteNote => 'もう 1 台がコンピューターなら、その「デバイスを追加」に貼り付け';
}
