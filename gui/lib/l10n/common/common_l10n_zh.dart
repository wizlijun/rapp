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

  @override
  String get save => '保存';

  @override
  String get saved => '已保存';

  @override
  String get ok => '确定';

  @override
  String get retry => '重试';

  @override
  String get tryAgain => '再试一次';

  @override
  String get next => '下一步';

  @override
  String get back => '返回';

  @override
  String get delete => '删除';

  @override
  String get edit => '编辑';

  @override
  String get refresh => '刷新';

  @override
  String get loading => '读取中…';

  @override
  String get done => '完成';

  @override
  String get online => '在线';

  @override
  String get offline => '离线';

  @override
  String get quit => '退出';

  @override
  String get paste => '粘贴';

  @override
  String get more => '更多';

  @override
  String get send => '发送';

  @override
  String get gotIt => '知道了';

  @override
  String get openSystemSettings => '打开系统设置';

  @override
  String get thisDevice => '本机';

  @override
  String get reconnect => '重连';

  @override
  String get disconnect => '断开';

  @override
  String get share => '分享';

  @override
  String get restoreDefaults => '恢复默认';

  @override
  String get notSet => '未设置';

  @override
  String get later => '稍后';

  @override
  String get install => '安装';

  @override
  String get unknown => '未知';

  @override
  String get connecting => '连接中';

  @override
  String get open => '打开';

  @override
  String get newItem => '新建';

  @override
  String get allow => '允许';
}
