// 全局设置 → 语音识别: which engine the next hold-to-talk press uses, and where its model is (voice engine status
// design 2026-12-01; X-ASR design 2026-12-08). A model that is not there has 下载, a failed one 重试; a download shows
// its progress here. The X-ASR model comes from its makers, not from us: 下载 first says whose it is and its licence.
import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../embed/voice_input.dart';
import 'controls.dart';
import 'side_panel.dart' show settingsRowHeight;
import 'tokens.dart';
import 'popup_motion.dart';

/// The engine's name as the row shows it.
String voiceEngineLabel(String engine) => switch (engine) {
      'xasr' => 'X-ASR 离线识别',
      'wx' => '微信离线识别',
      'apple' || 'system' => '系统识别',
      'whisper' => 'Whisper 本地识别',
      _ => '暂不可用',
    };

String _mb(int bytes) => '${(bytes / 1000000).round()}';

/// The line under the engine: where the model is; null where there is no model to download.
String? voiceModelNote(VoiceEngineStatus s) {
  final whisper = s.engine == 'whisper';
  final xasr = s.kind == 'xasr';
  final kind = whisper ? 'Whisper 模型' : (xasr ? 'X-ASR 模型' : '微信模型');
  final size = s.size > 0 ? '（约 ${_mb(s.size)} MB）' : '';
  switch (s.model) {
    case null:
      return null;
    case 'ready':
      return '$kind已就绪';
    case 'missing':
      if (xasr) return '可以下载 X-ASR 离线模型$size，在本机识别，录音不上传';
      return whisper ? '$kind未下载$size，第一次按住说话也会自动下载' : '$kind未下载$size，下好后自动换成微信离线识别';
    case 'downloading':
      final pct = ((s.fraction ?? 0) * 100).floor();
      final of = s.total > 0 ? '（${_mb(s.received)} / ${_mb(s.total)} MB）' : '';
      return '$kind下载中 $pct%$of';
    case 'unpacking':
      return '$kind下载好了，正在解压';
    case 'loading':
      return '正在加载$kind';
    case 'unsupported':
      return '这台设备跑不了$kind';
    case 'disk_short':
      return s.size > 0 ? '空间不够，下载$kind要约 ${_mb((xasr ? 4 : 3) * s.size)} MB 空间' : '空间不够，下不了$kind';
    case 'failed':
      return switch (s.error) {
        'load' => '$kind加载失败，点重试重新下载',
        'wifi' => '$kind只在 Wi-Fi 下下载，连上 Wi-Fi 再点重试',
        'network' => '$kind下载失败：网络不通',
        'stopped' => '$kind没下完，点重试接着下',
        'check' => '$kind下载失败：文件不完整',
        'unpack' => '$kind下载失败：解压不了',
        'disk' => '$kind下载失败：存不下',
        _ => '$kind下载失败',
      };
    default:
      return null;
  }
}

/// The line about other people's voices: what the picked microphone mode does, or that 语音突显 is there to pick.
String micModeNote(String mode) =>
    mode == 'isolation' ? '已开「语音突显」，会压低旁边的声音' : '旁边有人说话？在麦克风模式里选「语音突显」';

/// Asked before the X-ASR model's first download: whose it is, where it comes from, its licence. False on 取消.
Future<bool> confirmModelDownload(BuildContext context, int size) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (context) => AlertDialog(
        title: const Text('下载离线语音模型？'),
        content: Text('X-ASR 中英文语音模型，约 ${_mb(size)} MB。下好后在这台设备上识别，录音不上传。\n\n'
            '模型由 X-ASR 项目制作、sherpa-onnx 项目转换，按 Apache-2.0 许可使用。rApp 的安装包里不带它。\n\n'
            'rapphub.com 会按你的地区转到 GitHub 或 ModelScope 下载，下完核对是不是原文件。'
            '${defaultTargetPlatform == TargetPlatform.iOS ? '\n\n可以锁屏或切到别的 app，会接着下。下好后回到 rApp 解压。' : ''}'),
        actions: [
          RappButton.quiet(
              key: const Key('voice-model-cancel'), label: '取消', onPressed: () => Navigator.pop(context, false)),
          RappButton.secondary(
              key: const Key('voice-model-ok'), label: '下载', onPressed: () => Navigator.pop(context, true)),
        ],
      ),
    ) ==
    true;

/// Asked before the model is deleted. False on 取消.
Future<bool> confirmModelDelete(BuildContext context) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (context) => AlertDialog(
        title: const Text('删除离线语音模型？'),
        content: const Text('删除后用系统识别。想再用，要重新下载。'),
        actions: [
          RappButton.quiet(
              key: const Key('voice-model-cancel'), label: '取消', onPressed: () => Navigator.pop(context, false)),
          RappButton.danger(
              key: const Key('voice-model-ok'), label: '删除', onPressed: () => Navigator.pop(context, true)),
        ],
      ),
    ) ==
    true;

class VoiceEngineRow extends StatefulWidget {
  const VoiceEngineRow({super.key, required this.voice, required this.style});

  /// Null: this device has no voice input; the row shows only on Android, where that means no Chinese recogniser.
  final VoiceInput? voice;
  final TextStyle style;

  @override
  State<VoiceEngineRow> createState() => _VoiceEngineRowState();
}

class _VoiceEngineRowState extends State<VoiceEngineRow> {
  @override
  void initState() {
    super.initState();
    widget.voice?.refreshStatus();
  }

  @override
  void didUpdateWidget(VoiceEngineRow old) {
    super.didUpdateWidget(old);
    if (old.voice != widget.voice) widget.voice?.refreshStatus();
  }

  @override
  Widget build(BuildContext context) {
    final voice = widget.voice;
    if (voice == null) {
      if (defaultTargetPlatform != TargetPlatform.android) return const SizedBox.shrink();
      return _view(context, const VoiceEngineStatus(engine: 'none'), note: '本机没有可用的中文语音识别');
    }
    return ValueListenableBuilder<VoiceEngineStatus?>(
      valueListenable: voice.engineStatus,
      builder: (context, s, _) => s == null ? const SizedBox.shrink() : _view(context, s, note: voiceModelNote(s)),
    );
  }

  Future<void> _download(VoiceEngineStatus s) async {
    if (s.kind == 'xasr' && s.model == 'missing' && !await confirmModelDownload(context, s.size)) return;
    await widget.voice?.downloadModel();
  }

  /// What 麦克风模式 could not do, until the next tap.
  String? _micError;

  Future<void> _micMode() async {
    final error = await widget.voice?.chooseMicMode();
    if (mounted) setState(() => _micError = error);
  }

  Future<void> _delete() async {
    if (await confirmModelDelete(context)) await widget.voice?.deleteModel();
  }

  Widget _view(BuildContext context, VoiceEngineStatus s, {String? note}) {
    final t = RappTokens.of(context);
    final small = widget.style;
    final muted = small.copyWith(color: t.muted);
    final mic = s.micMode;
    final busy = s.model == 'downloading' || s.model == 'unpacking' || s.model == 'loading';
    final bar = ClipRRect(
      borderRadius: BorderRadius.circular(2),
      child: LinearProgressIndicator(
        key: const Key('voice-engine-progress'),
        value: s.fraction,
        minHeight: 3,
        color: t.accent,
        backgroundColor: t.eink ? t.bg : t.muted.withValues(alpha: 0.2),
      ),
    );
    return Column(key: const Key('voice-engine'), crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      SizedBox(
        height: settingsRowHeight(Theme.of(context).platform),
        child: Row(children: [
          Expanded(child: Text('语音识别', style: small)),
          Text(voiceEngineLabel(s.engine), key: const Key('voice-engine-name'), style: muted),
        ]),
      ),
      if (note != null)
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Row(children: [
            Expanded(child: Text(note, key: const Key('voice-engine-note'), style: muted)),
            if (s.canDownload) ...[
              const SizedBox(width: 8),
              RappButton.quiet(
                key: const Key('voice-engine-download'),
                label: s.model == 'missing' ? '下载' : '重试',
                onPressed: () => _download(s),
              ),
            ],
            if (s.canDelete) ...[
              const SizedBox(width: 8),
              RappButton.quiet(key: const Key('voice-engine-delete'), label: '删除', onPressed: _delete),
            ],
          ]),
        ),
      if (busy)
        Padding(
          padding: const EdgeInsets.only(bottom: 6),
          // Paper: a bar with no fraction yet would sweep; it is the still word 加载中 instead.
          child: s.fraction == null ? BusyMark(spinner: bar, style: muted) : bar,
        ),
      if (mic != null)
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Row(children: [
            Expanded(child: Text(_micError ?? micModeNote(mic), key: const Key('voice-mic-note'), style: muted)),
            const SizedBox(width: 8),
            RappButton.quiet(key: const Key('voice-mic-mode'), label: '麦克风模式', onPressed: _micMode),
          ]),
        ),
    ]);
  }
}
