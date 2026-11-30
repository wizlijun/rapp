// Android's voice input: the system recognizer (spec §11, U6) with its own wording. Android asks only for the
// microphone (no speech-recognition permission), so the iOS hint about 语音识别权限 does not apply. The language
// follows the system's list, Chinese first, as on iOS (SpeechHost.speechLanguage).
// The wx build swaps in the WeChat offline model (offline ASR design §5.4): its own hint and final wait.
import 'embed/voice_input.dart';

const androidVoiceDenied = '需要麦克风权限';
const androidVoiceUnavailable = '语音识别暂时不可用，请重试，或用输入法上的语音键';
const androidVoiceLanguageHint = '识别语言跟随系统，系统语言里有中文就用中文。用的是系统自带的识别服务';

const androidWxLanguageHint = '用的是离线语音模型，只认中文';

/// The wx build (`RAPP_SPEECH=wx scripts/build-android.sh`, offline ASR design §5.5): the WeChat offline model
/// in place of the system recognizer, and no in-app updater.
const androidSpeechWx = String.fromEnvironment('RAPP_SPEECH') == 'wx';

/// The [VoiceInput] `main_android.dart` hands to the app once the recognizer said it can take Chinese. [wx]: the
/// offline model's hint and its 5.1 s final wait (Kotlin's 5 s grace plus a little), until `engine` answers.
VoiceInput androidVoiceInput({bool wx = false}) =>
    VoiceInput(finalWait: wx ? const Duration(milliseconds: 5100) : const Duration(seconds: 2))
      ..deniedText = androidVoiceDenied
      ..unavailableText = androidVoiceUnavailable
      ..languageHint = wx ? androidWxLanguageHint : androidVoiceLanguageHint;
