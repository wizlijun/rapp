import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_words.dart';
import 'say_bar.dart';

/// A window rule was just added: say so, with 撤销 running [undo] (and a ×; down on its own like any line with a button).
void ruleSnack(ScaffoldMessengerState messenger, String text, VoidCallback undo) =>
    sayBar(messenger, text, action: SnackBarAction(label: uiMNow.ruleSnackUndo, onPressed: undo), replace: true);
