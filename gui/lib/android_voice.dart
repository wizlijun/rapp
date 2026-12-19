// Android's voice input: by default (`RAPP_SPEECH=xasr`, as on macOS and iOS) the X-ASR offline model once the user
// has downloaded it, Android's system recognizer until then. `RAPP_SPEECH=system` builds the system recognizer only.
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
