// Android's voice input: by default (`RAPP_SPEECH=xasr`, as on macOS and iOS) the X-ASR offline model once the user
// has downloaded it, Android's system recognizer until then. `RAPP_SPEECH=system` builds the system recognizer only.
import 'embed/voice_input.dart';

const androidVoiceDenied = '需要麦克风权限';
const androidVoiceUnavailable = '语音识别暂时不可用，请重试，或用输入法上的语音键';
const androidVoiceLanguageHint = '识别语言跟随系统，系统语言里有中文就用中文。用的是系统自带的识别服务';

const androidXasrLanguageHint = '现在用系统识别；在设置的「语音识别」里下载离线模型后，改在本机识别中文和英文';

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
