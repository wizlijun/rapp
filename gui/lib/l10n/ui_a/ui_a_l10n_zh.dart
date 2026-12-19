// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_a_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class UiAL10nZh extends UiAL10n {
  UiAL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get firstRunConnectable => '让这台电脑可以被连';

  @override
  String get firstRunAddDevice => '加上你的另一台设备';

  @override
  String get firstRunFirstTerm => '开第一个终端';

  @override
  String firstRunDone(int devices, int terms) {
    return '上手完成：已连上 $devices 台设备，开了 $terms 个终端';
  }

  @override
  String get firstRunAway => '离开 Wi-Fi 也想连？';

  @override
  String get firstRunTermHow => '在手机上点这台电脑的「终端」，再点「新建」';

  @override
  String get firstRunOpenSettings => '打开系统设置';

  @override
  String get firstRunGrantNote => '授权后这里会自动变成 ✓';

  @override
  String get firstRunScan => '用手机上的 rApp 扫一下';

  @override
  String get firstRunScanNote => '它等同于密码，别让别人拍到';

  @override
  String get firstRunShowQr => '显示二维码';

  @override
  String get firstRunCopy => '复制连接串';

  @override
  String get firstRunPasteNote => '另一台是电脑？在它的「添加设备」里粘贴';
}
