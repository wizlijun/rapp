// Android's voice input: the system recognizer (spec §11, U6) with its own wording. Android asks only for the
// microphone (no speech-recognition permission) and always recognizes Chinese (cmn-Hans-CN), so the iOS hints about
// 语音识别权限 and the system language do not apply.
import 'embed/voice_input.dart';

const androidVoiceDenied = '需要麦克风权限';
const androidVoiceUnavailable = '语音识别暂时不可用，请重试，或用输入法上的语音键';
const androidVoiceLanguageHint = '语音按中文识别，用的是系统自带的识别服务';

/// The [VoiceInput] `main_android.dart` hands to the app once the recognizer said it can take Chinese.
VoiceInput androidVoiceInput() => VoiceInput(finalWait: const Duration(seconds: 2))
  ..deniedText = androidVoiceDenied
  ..unavailableText = androidVoiceUnavailable
  ..languageHint = androidVoiceLanguageHint;
