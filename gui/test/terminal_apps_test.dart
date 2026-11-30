import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/terminal_apps.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/session_model.dart';

void main() {
  test('a pixel terminal reads 「（GUI）」 once; the text terminal and other apps keep their names', () {
    expect(guiAppName('com.apple.Terminal', '终端'), '终端（GUI）');
    expect(guiAppName('com.mitchellh.ghostty', 'Ghostty'), 'Ghostty（GUI）');
    expect(guiAppName('com.googlecode.iterm2', 'iTerm2（GUI）'), 'iTerm2（GUI）');
    expect(guiAppName('terms:', '终端'), '终端');
    expect(guiAppName('com.apple.Safari', 'Safari'), 'Safari');
  });

  test('a pixel Terminal session is titled 终端（GUI）, even when its record still has the old name', () {
    SessionEntry entry(String app, String name) =>
        SessionEntry(sid: 1, id: '111', app: app, appName: name, device: 'Mac', path: '', lamp: Lamp.active);
    expect(entry('com.apple.Terminal', '终端').title, '终端（GUI）');
    expect(entry('com.apple.Safari', 'Safari').title, 'Safari');
  });
}
