/// 「平板」: the phone form's button that asks for the Pad form by hand (spec §5.3).
library;

import 'package:flutter/material.dart';

import '../ui/tokens.dart';
import 'form.dart';
import 'widgets.dart' show PhoneFloatButton, phoneTap;
import '../l10n/words.dart';

class PadFormButton extends StatelessWidget {
  const PadFormButton({super.key, required this.choice, this.floating = false});
  final FormChoice choice;

  /// Over a session's picture: a [PhoneFloatButton] (7c).
  final bool floating;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: choice,
      builder: (context, _) {
        if (!choice.canWantPad) return const SizedBox.shrink();
        if (floating) {
          return PhoneFloatButton(key: const Key('pad-form-button'), label: context.phoneWords.formPad, onPressed: choice.wantPad);
        }
        final t = RappTokens.of(context);
        return InkWell(
          key: const Key('pad-form-button'),
          onTap: choice.wantPad,
          child: Container(
            constraints: const BoxConstraints(minWidth: phoneTap, minHeight: phoneTap),
            alignment: Alignment.center,
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(Icons.tablet_mac_outlined, size: 20, color: t.text),
              const SizedBox(width: 4),
              Text(context.phoneWords.formPad, style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text)),
            ]),
          ),
        );
      },
    );
  }
}
