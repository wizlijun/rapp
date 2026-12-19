// 全局设置 → 语音识别: which engine the next hold-to-talk press uses, and where its model is (voice engine status
// design 2026-12-01; X-ASR design 2026-12-08). A model that is not there has 下载, a failed one 重试; a download shows
// its progress here. The X-ASR model comes from its makers, not from us: 下载 first says whose it is and its licence.
import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../embed/voice_input.dart';
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import 'controls.dart';
import 'side_panel.dart' show settingsRowHeight;
import 'tokens.dart';
import 'popup_motion.dart';

/// The engine's name as the row shows it.
String voiceEngineLabel(String engine, [UiML10n? w]) {
  w ??= uiMNow;
  return switch (engine) {
    'xasr' => w.voiceEngineXasr,
    'wx' => w.voiceEngineWx,
    'apple' || 'system' => w.voiceEngineSystem,
    'whisper' => w.voiceEngineWhisper,
    _ => w.voiceEngineUnavailable,
  };
}

String _mb(int bytes) => '${(bytes / 1000000).round()}';

/// The line under the engine: where the model is; null where there is no model to download.
String? voiceModelNote(VoiceEngineStatus s, [UiML10n? w]) {
  w ??= uiMNow;
  final whisper = s.engine == 'whisper';
  final xasr = s.kind == 'xasr';
  final kind = whisper ? w.voiceEngineModelWhisper : (xasr ? w.voiceEngineModelXasr : w.voiceEngineModelWx);
  final size = s.size > 0 ? w.voiceEngineSize(_mb(s.size)) : '';
  switch (s.model) {
    case null:
      return null;
    case 'ready':
      return w.voiceEngineReady(kind);
    case 'missing':
      if (xasr) return w.voiceEngineXasrMissing(size);
      return whisper ? w.voiceEngineWhisperMissing(kind, size) : w.voiceEngineWxMissing(kind, size);
    case 'downloading':
      final pct = ((s.fraction ?? 0) * 100).floor();
      final of = s.total > 0 ? w.voiceEngineProgressOf(_mb(s.received), _mb(s.total)) : '';
      return w.voiceEngineDownloading(kind, pct, of);
    case 'unpacking':
      return w.voiceEngineUnpacking(kind);
    case 'loading':
      return w.voiceEngineLoading(kind);
    case 'unsupported':
      return w.voiceEngineUnsupported(kind);
    case 'disk_short':
      return s.size > 0 ? w.voiceEngineDiskShortSize(kind, _mb((xasr ? 4 : 3) * s.size)) : w.voiceEngineDiskShort(kind);
    case 'failed':
      return switch (s.error) {
        'load' => w.voiceEngineFailedLoad(kind),
        'wifi' => w.voiceEngineFailedWifi(kind),
        'network' => w.voiceEngineFailedNetwork(kind),
        'stopped' => w.voiceEngineFailedStopped(kind),
        'check' => w.voiceEngineFailedCheck(kind),
        'unpack' => w.voiceEngineFailedUnpack(kind),
        'disk' => w.voiceEngineFailedDisk(kind),
        _ => w.voiceEngineFailed(kind),
      };
    default:
      return null;
  }
}

/// The line about other people's voices: what the picked microphone mode does, or that 语音突显 is there to pick.
String micModeNote(String mode, [UiML10n? w]) {
  w ??= uiMNow;
  return mode == 'isolation' ? w.voiceEngineIsolationOn : w.voiceEngineIsolationHint;
}

/// Asked before the X-ASR model's first download: whose it is, where it comes from, its licence. False on 取消.
Future<bool> confirmModelDownload(BuildContext context, int size) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (context) {
        final w = context.uiMWords;
        return AlertDialog(
          title: Text(w.voiceEngineDownloadTitle),
          content: Text('${w.voiceEngineDownloadBody(_mb(size))}'
              '${defaultTargetPlatform == TargetPlatform.iOS ? '\n\n${w.voiceEngineDownloadIos}' : ''}'),
          actions: [
            RappButton.quiet(
                key: const Key('voice-model-cancel'),
                label: context.commonWords.cancel,
                onPressed: () => Navigator.pop(context, false)),
            RappButton.secondary(
                key: const Key('voice-model-ok'), label: w.voiceEngineDownload, onPressed: () => Navigator.pop(context, true)),
          ],
        );
      },
    ) ==
    true;

/// Asked before the model is deleted. False on 取消.
Future<bool> confirmModelDelete(BuildContext context) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (context) {
        final w = context.uiMWords;
        return AlertDialog(
          title: Text(w.voiceEngineDeleteTitle),
          content: Text(w.voiceEngineDeleteBody),
          actions: [
            RappButton.quiet(
                key: const Key('voice-model-cancel'),
                label: context.commonWords.cancel,
                onPressed: () => Navigator.pop(context, false)),
            RappButton.danger(
                key: const Key('voice-model-ok'), label: w.voiceEngineDelete, onPressed: () => Navigator.pop(context, true)),
          ],
        );
      },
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
      return _view(context, const VoiceEngineStatus(engine: 'none'), note: context.uiMWords.voiceEngineNone);
    }
    return ValueListenableBuilder<VoiceEngineStatus?>(
      valueListenable: voice.engineStatus,
      builder: (context, s, _) => s == null ? const SizedBox.shrink() : _view(context, s, note: voiceModelNote(s, context.uiMWords)),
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
    final w = context.uiMWords;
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
          Expanded(child: Text(w.voiceEngineTitle, style: small)),
          Text(voiceEngineLabel(s.engine, w), key: const Key('voice-engine-name'), style: muted),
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
                label: s.model == 'missing' ? w.voiceEngineDownload : w.voiceEngineRetry,
                onPressed: () => _download(s),
              ),
            ],
            if (s.canDelete) ...[
              const SizedBox(width: 8),
              RappButton.quiet(key: const Key('voice-engine-delete'), label: w.voiceEngineDelete, onPressed: _delete),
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
            Expanded(child: Text(_micError ?? micModeNote(mic, w), key: const Key('voice-mic-note'), style: muted)),
            const SizedBox(width: 8),
            RappButton.quiet(key: const Key('voice-mic-mode'), label: w.voiceEngineMicMode, onPressed: _micMode),
          ]),
        ),
    ]);
  }
}
