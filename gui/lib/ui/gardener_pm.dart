// 畅想家 (host roles and maze spec §4, §11) on screen, outside the Host's settings: the small button on 全景's 项目 block
// when it shows 自由区, and the 自由区 row on the phone's 项目经理 page. Both open one picker: a device of the key, 去掉,
// or 关闭; picking another while there is one asks first. The 项目经理 pieces are reused (project_pm.dart): the
// button's box, the picker. They read and write the same [ProjectPms] as 「岗位」's 畅想家 switch.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import '../project_pm_model.dart';
import 'card_quit.dart' show confirmQuit;
import 'popup_motion.dart';
import 'project_pm.dart';
import 'tokens.dart';

/// 「畅想家：Host · 设备」, 「还没有畅想家」, or why it cannot be read; marks as [pmLineWords].
({String text, bool noHost, bool offline, bool none}) gardenerLineWords(
  ProjectPms pms,
  PmDevice Function(String id) info, {
  UiML10n? words,
}) {
  final w = words ?? uiMNow;
  final id = pms.gardener;
  if (id == null) {
    if (pms.loaded) return (text: w.gardenerNone, noHost: false, offline: false, none: true);
    final why = switch (pms.blocked) {
      PmBlock.noCenter => w.projectPmNoCenter,
      PmBlock.unreachable => w.projectPmUnreachable,
      _ => '…',
    };
    return (text: w.gardenerLine(why), noHost: false, offline: false, none: true);
  }
  final d = info(id);
  return (text: w.gardenerLine(_who(w, d)), noHost: d.host == null, offline: !d.online, none: false);
}

String _who(UiML10n w, PmDevice d) {
  final name = d.here ? w.projectPmNameHere(d.name) : d.name;
  return d.host == null ? name : '${d.host} · $name';
}

/// Picks 畅想家 from the devices of the key, or removes it; another one in its place is asked first.
Future<void> showGardenerPicker(BuildContext context, {required ProjectPms pms, required PmDevice Function(String id) info}) =>
    showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => GardenerDialog(pms: pms, info: info),
    );

/// 「自由区的畅想家」: [PmPickerDialog] on `free.gardener`.
class GardenerDialog extends StatelessWidget {
  const GardenerDialog({super.key, required this.pms, required this.info});
  final ProjectPms pms;
  final PmDevice Function(String id) info;

  @override
  Widget build(BuildContext context) {
    final w = context.uiMWords;
    return PmPickerDialog(
      pms: pms,
      info: info,
      title: w.gardenerDialogTitle,
      hint: w.gardenerPickHint,
      current: () => pms.gardener,
      write: pms.setGardener,
      // One per key: the one there is stops being it (spec §11, 「打开就换成这一台（确认一次）」).
      confirmSwitch: (context, now, next) {
        final w = context.uiMWords;
        return confirmQuit(context, w.gardenerSwitchConfirm(_who(w, next), _who(w, now)), ok: context.commonWords.ok);
      },
    );
  }
}

/// 畅想家 on 全景's 项目 block in 自由区, top right, as [ProjectPmChip]: their Host's name (the device's when it has no
/// Host), 「设畅想家」 when there is none; a tap opens the picker. Reads the document again when it shows, at most every 20 s.
class GardenerChip extends StatefulWidget {
  const GardenerChip({super.key, required this.pms, required this.info});
  final ProjectPms pms;
  final PmDevice Function(String id) info;

  @override
  State<GardenerChip> createState() => _GardenerChipState();
}

class _GardenerChipState extends State<GardenerChip> {
  @override
  void initState() {
    super.initState();
    unawaited(widget.pms.refreshSoon());
  }

  @override
  void didUpdateWidget(GardenerChip old) {
    super.didUpdateWidget(old);
    unawaited(widget.pms.refreshSoon());
  }

  void _open() => unawaited(showGardenerPicker(context, pms: widget.pms, info: widget.info));

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: widget.pms,
      builder: (context, _) {
        final id = widget.pms.gardener;
        final d = id == null ? null : widget.info(id);
        final words = context.uiMWords;
        final w = gardenerLineWords(widget.pms, widget.info, words: words);
        final label = d != null ? (d.host ?? d.name) : (widget.pms.loaded ? words.gardenerSet : words.gardenerTitle);
        final colour = d != null && (!d.online || d.host == null)
            ? t.warn
            : (d == null && !widget.pms.loaded ? t.muted : t.text);
        final said = [w.text, if (w.noHost) words.projectPmNoHost, if (w.offline) words.projectPmOffline].join(words.projectPmSep);
        return PmChipBox(id: 'count-gardener', label: label, colour: colour, said: said, onTap: _open);
      },
    );
  }
}

/// 「畅想家：…」 under 自由区 on the phone's 项目经理 page, as [ProjectPmLine]; a tap opens the picker.
class GardenerLine extends StatefulWidget {
  const GardenerLine({super.key, required this.pms, required this.info, this.minHeight});
  final ProjectPms pms;
  final PmDevice Function(String id) info;

  /// The row's tap height (the phone's is taller).
  final double? minHeight;

  @override
  State<GardenerLine> createState() => _GardenerLineState();
}

class _GardenerLineState extends State<GardenerLine> {
  @override
  void initState() {
    super.initState();
    unawaited(widget.pms.refreshSoon());
  }

  @override
  void didUpdateWidget(GardenerLine old) {
    super.didUpdateWidget(old);
    unawaited(widget.pms.refreshSoon());
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: widget.pms,
      builder: (context, _) {
        final words = context.uiMWords;
        final w = gardenerLineWords(widget.pms, widget.info, words: words);
        final base = Theme.of(context).textTheme.bodySmall?.copyWith(color: w.none ? t.muted : t.text);
        return InkWell(
          key: const Key('gardener-line'),
          onTap: () => unawaited(showGardenerPicker(context, pms: widget.pms, info: widget.info)),
          child: Container(
            constraints: BoxConstraints(minHeight: widget.minHeight ?? 28),
            alignment: Alignment.centerLeft,
            child: Row(
              children: [
                Icon(Icons.support_agent, size: 14, color: t.muted),
                const SizedBox(width: 6),
                Expanded(
                  child: Text.rich(
                    TextSpan(
                      children: [
                        TextSpan(text: w.text),
                        if (w.noHost) pmMark(' · ${words.projectPmNoHost}', t.warn),
                        if (w.offline) pmMark(' · ${words.projectPmOffline}', t.warn),
                      ],
                    ),
                    key: const Key('gardener-words'),
                    style: base,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                Icon(Icons.chevron_right, size: 16, color: t.muted),
              ],
            ),
          ),
        );
      },
    );
  }
}
