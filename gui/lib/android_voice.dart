// Android's voice input: by default (`RAPP_SPEECH=xasr`, as on macOS and iOS) the X-ASR offline model once the user
// has downloaded it, Android's system recognizer until then. `RAPP_SPEECH=system` builds the system recognizer only.
import 'dart:async';

import 'embed/voice_input.dart';
import 'l10n/root/root_now.dart';

String get androidVoiceDenied => rootNow.androidVoiceDenied;
String get androidVoiceUnavailable => rootNow.androidVoiceUnavailable;
String get androidVoiceLanguageHint => rootNow.androidVoiceLanguageHint;

String get androidXasrLanguageHint => rootNow.androidVoiceXasrLanguageHint;

/// The default build (`RAPP_SPEECH=xasr`) carries the offline engine; `--dart-define=RAPP_SPEECH=system` keeps only the
/// system recognizer.
const androidSpeechXasr = String.fromEnvironment('RAPP_SPEECH', defaultValue: 'xasr') != 'system';

/// The [VoiceInput] `main_android.dart` hands to the app once native said voice is available. [xasr]: the
/// auto-engine's hint and its 5.1 s final wait (Kotlin's 5 s grace plus a little), until `engine` answers.
VoiceInput androidVoiceInput({bool xasr = androidSpeechXasr}) =>
    VoiceInput(finalWait: xasr ? const Duration(milliseconds: 5100) : const Duration(seconds: 2))
      ..deniedText = androidVoiceDenied
      ..unavailableText = androidVoiceUnavailable
      ..languageHint = xasr ? androidXasrLanguageHint : androidVoiceLanguageHint;

/// What `main_android.dart` hands to the app from native's answer [asked] to `available`: [now] waits at most [wait] for it,
/// so a cold start is never held up long; when it came later than that, [later] still gives the voice once native says yes
/// (within [lateWait]), so hold to talk comes in this run, not only the next (android-parity: iOS has no such wait). A failure
/// is a no.
({Future<VoiceInput?> now, Future<VoiceInput?> later}) androidVoiceAnswers(Future<bool> asked,
    {Duration wait = const Duration(seconds: 3),
    Duration lateWait = const Duration(seconds: 60),
    VoiceInput Function()? make,
    void Function(String)? log}) {
  final mk = make ?? androidVoiceInput;
  final safe = asked.catchError((Object _) => false);
  var late = false;
  final now = safe.timeout(wait, onTimeout: () {
    late = true;
    log?.call('speech available: timed out, still listening for the answer');
    return false;
  }).then((ok) => ok ? mk() : null);
  final later = now.then((v) async {
    if (v != null || !late) return null;
    final ok = await safe.timeout(lateWait, onTimeout: () => false);
    return ok ? mk() : null;
  });
  return (now: now, later: later);
}
