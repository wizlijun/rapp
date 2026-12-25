/// The 助理 page: what the user said to it, kept on this phone (V1c Task 16, V8, V10). Read only now (round-table spec
/// §7.3, the owner's word 12-25): what is said from the home page goes to the group chat; the notes kept before stay
/// here to read and copy. Nothing on it goes to a terminal.
library;

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../ui/tokens.dart';
import 'assistant_store.dart';
import 'phone_nav.dart';
import 'widgets.dart';
import '../l10n/words.dart';
import '../l10n/phone/phone_l10n.dart';

class AssistantPage extends StatefulWidget {
  const AssistantPage({super.key, required this.store, required this.nav});
  final AssistantStore store;
  final PhoneNav nav;

  @override
  State<AssistantPage> createState() => _AssistantPageState();
}

class _AssistantPageState extends State<AssistantPage> {
  Timer? _copiedTimer;
  bool _copied = false;

  @override
  void dispose() {
    _copiedTimer?.cancel();
    super.dispose();
  }

  Future<void> _copy(String text) async {
    await Clipboard.setData(ClipboardData(text: text));
    if (!mounted) return;
    setState(() => _copied = true);
    _copiedTimer?.cancel();
    _copiedTimer = Timer(const Duration(seconds: 2), () {
      if (mounted) setState(() => _copied = false);
    });
  }

  static String _when(int at, PhoneL10n w) {
    final d = DateTime.fromMillisecondsSinceEpoch(at);
    String two(int v) => v.toString().padLeft(2, '0');
    return w.widgetsDate('${d.month}', '${d.day}', '${two(d.hour)}:${two(d.minute)}');
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    return PhonePage(
      title: context.phoneWords.sheetAssistant,
      // Opened from the 聊天 list: back there.
      onBack: widget.nav.back,
      trailing: _copied
          ? Padding(
              padding: const EdgeInsets.only(right: 16),
              child: Text(context.commonWords.copied, style: style.copyWith(color: t.on)),
            )
          : null,
      child: ListenableBuilder(
        listenable: widget.store,
        builder: (context, _) {
          final notes = widget.store.notes;
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: Text(context.phoneWords.assistantMoved, key: const Key('assistant-moved'), style: style.copyWith(color: t.muted)),
              ),
              const SizedBox(height: 12),
              Expanded(
                child: ListView(
                  padding: const EdgeInsets.symmetric(horizontal: 16),
                  children: [
                    for (final n in notes)
                      Padding(
                        key: Key('note-${n.id}'),
                        padding: const EdgeInsets.only(bottom: 12),
                        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                          Expanded(
                            child: InkWell(
                              onLongPress: () => _copy(n.text),
                              child: Container(
                                constraints: const BoxConstraints(minHeight: phoneTap),
                                alignment: Alignment.centerLeft,
                                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                                  Text(n.text, style: style.copyWith(color: t.text)),
                                  Text(
                                    [_when(n.at, context.phoneWords), if (n.project != null) n.project!].join(' · '),
                                    style: style.copyWith(color: t.muted),
                                  ),
                                ]),
                              ),
                            ),
                          ),
                        ]),
                      ),
                  ],
                ),
              ),
              SizedBox(height: 12 + MediaQuery.paddingOf(context).bottom),
            ],
          );
        },
      ),
    );
  }
}
