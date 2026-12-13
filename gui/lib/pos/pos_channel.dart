// 原生的「取一次位置」和「打开系统设置」（通道 `rapp/pos`，pos report spec §7.2）。iOS、macOS 是 Swift，安卓是 Kotlin。
//
// `fetch` 的回复：成功 `{"ok":true,"lat","lon","acc","place"?:{country,province,city,poi}}`；失败
// `{"ok":false,"code":"denied"|"off"|"timeout"|"error","detail"?}`。
import 'dart:async';

import 'package:flutter/services.dart';

/// 取位置的来源；测试里换成假的。
abstract class PosSource {
  /// 取一次。从不抛错：出了问题回 `{"ok":false,"code":…}`。
  Future<Map<String, Object?>> fetch();

  /// 打开系统设置里 rApp 的定位权限页。
  Future<void> openSettings();
}

class PosChannel implements PosSource {
  /// [limit]：整次的上限。原生取位 15 秒、反查地名 10 秒，再留些余量。
  PosChannel({this.limit = const Duration(seconds: 30)});

  static const _ch = MethodChannel('rapp/pos');
  final Duration limit;

  @override
  Future<Map<String, Object?>> fetch() async {
    try {
      final r = await _ch.invokeMethod<Object?>('fetch').timeout(limit);
      if (r is Map) return {for (final e in r.entries) if (e.key is String) e.key as String: e.value};
      return const {'ok': false, 'code': 'error', 'detail': 'no reply'};
    } on TimeoutException {
      return const {'ok': false, 'code': 'timeout'};
    } on MissingPluginException {
      return const {'ok': false, 'code': 'error', 'detail': 'no plugin'};
    } catch (e) {
      return {'ok': false, 'code': 'error', 'detail': e is PlatformException ? e.code : 'failed'};
    }
  }

  @override
  Future<void> openSettings() async {
    try {
      await _ch.invokeMethod<Object?>('openSettings');
    } catch (_) {}
  }
}
