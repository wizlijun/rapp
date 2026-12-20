// 全局设置 and the phone's 设置 → 清除网页数据 (built-in browser spec §16): forgets the logins and what web pages kept in the
// built-in browser's store, after a question. Where the store is not kept apart, says that logins go anyway.
import 'dart:async';

import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

/// Whether this device has the built-in browser, whose data the row clears: a phone or tablet.
bool get webDataHere => touchPlatform(defaultTargetPlatform);

class WebDataRow extends StatefulWidget {
  const WebDataRow({super.key, required this.style, this.channel});
  final TextStyle style;

  /// Defaults to [mobileChannel].
  final MobileChannel? channel;

  @override
  State<WebDataRow> createState() => _WebDataRowState();
}

class _WebDataRowState extends State<WebDataRow> {
  /// Whether logins stay in the store; null until the channel says. Asked once: the settings are built again often.
  bool? _keeps;

  MobileChannel get _ch => widget.channel ?? mobileChannel;

  @override
  void initState() {
    super.initState();
    unawaited(_ch.webKeepsLogin().then((keeps) {
      if (mounted) setState(() => _keeps = keeps);
    }, onError: (_) {}));
  }

  Future<void> _clear() async {
    final metrics = ControlMetrics.maybeOf(context);
    final w = context.phoneWords, cancel = context.commonWords.cancel;
    final sure = await showDialog<bool>(
          context: context,
          animationStyle: popupMotion(context),
          builder: (c) => ControlMetrics(
            minHeight: metrics?.minHeight,
            child: AlertDialog(
              title: Text(w.viewWebDataAsk),
              content: Text(w.viewWebDataLogout),
              actionsOverflowDirection: VerticalDirection.up,
              actions: [
                RappButton.quiet(key: const Key('web-data-cancel'), label: cancel, onPressed: () => Navigator.pop(c, false)),
                RappButton.primary(key: const Key('web-data-ok'), label: w.viewWebDataClear, onPressed: () => Navigator.pop(c, true)),
              ],
            ),
          ),
        ) ??
        false;
    if (!sure || !mounted) return;
    final bar = ScaffoldMessenger.maybeOf(context);
    var done = true;
    try {
      await _ch.clearWebData();
    } catch (_) {
      done = false;
    }
    if (bar != null && bar.mounted) sayBar(bar, done ? w.viewWebDataCleared : w.viewWebDataNotCleared);
  }

  @override
  Widget build(BuildContext context) {
    final height = ControlMetrics.maybeOf(context)?.minHeight ?? controlHeightFor(Theme.of(context).platform);
    final w = context.phoneWords;
    return InkWell(
      key: const Key('web-data-clear'),
      borderRadius: BorderRadius.circular(RappTokens.of(context).r),
      onTap: _clear,
      child: ConstrainedBox(
        constraints: BoxConstraints(minHeight: height),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
          child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(w.viewWebDataRow, style: widget.style),
            if (_keeps == false)
              Text(w.viewWebDataNoKeep,
                  style: widget.style.copyWith(color: RappTokens.of(context).muted)),
          ]),
        ),
      ),
    );
  }
}
