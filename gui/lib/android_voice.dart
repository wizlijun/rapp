// Android's voice input: by default (`RAPP_SPEECH=wx`, aligned with macOS/iOS official builds) carries the
// WeChat offline model with automatic fallback to Android's system recognizer until the model is ready (or on
// devices without dotprod). `RAPP_SPEECH=system` builds the system recognizer only.
import 'embed/voice_input.dart';

const androidVoiceDenied = '需要麦克风权限';
const androidVoiceUnavailable = '语音识别暂时不可用，请重试，或用输入法上的语音键';
const androidVoiceLanguageHint = '识别语言跟随系统，系统语言里有中文就用中文。用的是系统自带的识别服务';

const androidWxLanguageHint = '默认使用微信离线语音识别（中文），模型就绪前自动使用系统识别';

/// Official Android builds (`RAPP_SPEECH=wx`, the default) carry the WeChat offline model with system fallback;
/// `--dart-define=RAPP_SPEECH=system` keeps only the system recognizer.
const androidSpeechWx = String.fromEnvironment('RAPP_SPEECH', defaultValue: 'wx') != 'system';

/// The [VoiceInput] `main_android.dart` hands to the app once native said voice is available. [wx]: the
/// auto-engine's hint and its 5.1 s final wait (Kotlin's 5 s grace plus a little), until `engine` answers.
VoiceInput androidVoiceInput({bool wx = androidSpeechWx}) =>
    VoiceInput(finalWait: wx ? const Duration(milliseconds: 5100) : const Duration(seconds: 2))
      ..deniedText = androidVoiceDenied
      ..unavailableText = androidVoiceUnavailable
      ..languageHint = wx ? androidWxLanguageHint : androidVoiceLanguageHint;
