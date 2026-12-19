// 看演示: the app over two sample devices, for someone with no computer running rApp yet (and the App Store's
// reviewers). It has a state of its own in a temporary data dir, so nothing of it reaches the user's data.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show MethodChannel;

import '../embed/local_ime.dart';
import '../embed/session_port.dart';
import '../embed/voice_input.dart';
import '../hub_client.dart';
import '../l10n/words.dart';
import '../paths.dart';
import '../term/term_session_port.dart';
import '../ui/controls.dart';
import '../ui/device_os.dart';
import '../ui/main_state.dart';
import '../ui/prefs.dart';
import '../ui/tokens.dart';
import '../ui/unlock.dart';
import 'demo_hub.dart';

/// App pictures need a real computer: a port that opens none.
class DemoSessionPort extends SessionPort {
  @override
  Stream<SessionEvent> get events => const Stream.empty();
  @override
  Future<Object?> invoke(String method, Map<String, Object?> args) async => null;
}

class Demo {
  Demo._(this._dir, this._hub, this._term, this.state);

  final Directory _dir;
  final HubClient _hub;
  final TermSessionPort _term;
  final MainState state;

  /// [theme] is the one the app shows now. [tmp] is for tests.
  static Demo start({RappTheme theme = RappTheme.matrix, DeviceOs? localOs, Directory? tmp, DemoHub? transport}) {
    final dir = (tmp ?? Directory.systemTemp).createTempSync('rapp-demo');
    final data = DataDir(dir.path);
    Directory(data.localDir).createSync(recursive: true);
    final hub = HubClient(transport ?? DemoHub());
    final term = TermSessionPort();
    final state = MainState(
      hub: hub,
      data: data,
      prefs: UiPrefs()..theme = theme,
      port: DemoSessionPort(),
      termPort: term,
      localOs: localOs,
      localIme: const NoLocalIme(),
      unlockStore: UnlockStore(supported: false, memory: false),
      // Not the real speech channel: its one handler stays the app's own.
      voice: VoiceInput(channel: const MethodChannel('rapp/demo-speech')),
    )..overview = true;
    return Demo._(dir, hub, term, state);
  }

  /// Once its widgets are gone.
  Future<void> stop() async {
    state.dispose();
    _term.dispose();
    await _hub.shutdown();
    _hub.dispose();
    try {
      await _dir.delete(recursive: true);
    } catch (_) {}
  }
}

/// The demo's line over [child], always there with its way out.
class DemoFrame extends StatelessWidget {
  const DemoFrame({super.key, required this.onExit, required this.child});

  final VoidCallback onExit;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    return Material(
      color: Theme.of(context).scaffoldBackgroundColor,
      child: Column(children: [
        SafeArea(
          bottom: false,
          child: Container(
            key: const Key('demo-bar'),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
            decoration: BoxDecoration(border: Border(bottom: BorderSide(color: t.line))),
            child: Row(children: [
              Expanded(child: Text(context.rootWords.demoModeBar, style: style.copyWith(color: t.muted))),
              RappButton.secondary(key: const Key('demo-exit'), label: context.rootWords.demoModeExit, onPressed: onExit),
            ]),
          ),
        ),
        Expanded(child: MediaQuery.removePadding(context: context, removeTop: true, child: child)),
      ]),
    );
  }
}
