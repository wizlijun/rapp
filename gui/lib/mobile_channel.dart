// What shared mobile code (background watch, fullscreen, the local section) asks of the platform, whichever
// of `rapp/ios` or `rapp/android` is behind it. Which one is used is decided by the entry point, never here.
import 'ios_channel.dart';

/// The app's data folder.
abstract class MobilePaths {
  String get dataRoot;
}

/// The answer of `net`: whether one system HTTP request got through (China-region iOS devices: the 无线数据 prompt).
class MobileNet {
  const MobileNet({required this.ok, this.status = 0, this.error = ''});
  final bool ok;
  final int status;
  final String error;

  /// Nothing can get out (NSURLErrorNotConnectedToInternet, what the 无线数据 refusal gives): the app waits. A
  /// timeout or an HTTP error is not this; the hub then tries on its own.
  bool get blocked => !ok && error.contains('Code=-1009');
}

abstract class MobileChannel {
  Future<MobilePaths> paths();
  Future<String> deviceName();
  Future<String> version();
  Future<MobileNet> net();
  Future<void> openSettings();
  Future<void> keepAwake(bool on);
  Future<void> sessionActive(bool on);
  Future<void> fullscreen(bool on);
  Future<void> beginBackground();
  Future<void> endBackground();
  Future<void> openUrl(String url);

  /// The share sheet for [path] (a file or a folder).
  Future<void> share(String path);

  /// Open [path] with an app that can. None: PlatformException(code: 'no_app'). On iOS this is [share]; nobody calls it.
  Future<void> openFile(String path);

  /// Android: moveTaskToBack. iOS: nothing.
  Future<void> moveToBack();

  /// `pathChanged` (all platforms), `memoryWarning` (iOS).
  Stream<String> get events;
}

/// The one shared code uses. iOS's by default; main_android.dart swaps in the AndroidChannel first thing.
MobileChannel mobileChannel = iosChannel;
