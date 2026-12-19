// The device panel's 终端 entry: which apps it folds in, and what tapping it opens (spec §2.1, §2.2).
import '../hub_client.dart';
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../terminal_apps.dart';
import '../term/term_id.dart';

export '../terminal_apps.dart';

/// The entry's app id. Not `term:`, which [isTermApp] would take for a session.
const termsEntry = 'terms:';
/// The entry's name as data (favourites, [AppRef]s, the device panel's rows): kept as it is in every language, since it
/// is saved with a favourite and used in const values. What people see is [termsEntryLabel].
const termsEntryName = '终端';

/// The entry's name as shown, in the app's language ([w] when a widget has it).
String termsEntryLabel([UiML10n? w]) => (w ?? uiMNow).termsEntryName;

/// The device allows terminal sessions and the list came without an error.
bool showsTermsEntry(TermList? list) => list != null && !list.off && list.error == null;

List<HubApp> terminalAppsOf(List<HubApp> apps) => [for (final a in apps) if (terminalApps.contains(a.app)) a];

NewText _newText(TermHost local) => NewText(local.shells?.where((s) => s.isDefault).firstOrNull?.path);

/// What tapping the entry opens.
sealed class TermsTarget {
  const TermsTarget();
}

/// A session row, by its `term:` id.
class OpenTerm extends TermsTarget {
  const OpenTerm(this.app, this.name);
  final String app, name;
}

/// A terminal app's picture session.
class OpenPixels extends TermsTarget {
  const OpenPixels(this.bundle, this.name);
  final String bundle, name;
}

/// Text mode with no text terminal yet: open one with [shell], the default shell's path (null for an old device).
class NewText extends TermsTarget {
  const NewText(this.shell);
  final String? shell;
}

class NoTerminal extends TermsTarget {
  const NoTerminal();
}

/// [mode] is `text` or `pixels`. Text mode opens the latest text terminal, else a new one when this
/// machine has launchers; text mode that can open nothing is treated as pixels.
/// A device explicitly without graphics always uses text, including a saved pixels preference.
TermsTarget termsTarget({required String mode, required TermList list, required List<HubApp> apps, bool graphical = true}) {
  if (mode == 'text' || !graphical) {
    TermRow? latest(String backend) {
      TermRow? out;
      for (final r in list.terms) {
        if (parseTermId(r.id)?.backend != backend) continue;
        if (out == null || r.activity > out.activity) out = r;
      }
      return out;
    }

    final pty = latest('pty');
    if (pty != null) return OpenTerm(pty.id, termDisplayName(pty.shown, pty.host));
    final local = list.hosts.where((h) => h.host == null).firstOrNull;
    if (local != null && local.launchers.isNotEmpty) {
      return _newText(local);
    }
  }
  if (!graphical) return const NoTerminal();
  final first = terminalAppsOf(apps).firstOrNull;
  return first == null ? OpenPixels('com.apple.Terminal', guiAppName('com.apple.Terminal', 'Terminal')) : OpenPixels(first.app, first.name);
}

/// What the overview's 常用 · 终端 opens: in text mode with local launchers always a new terminal, else [termsTarget].
TermsTarget termsNewTarget({required String mode, required TermList list, required List<HubApp> apps, bool graphical = true}) {
  if (mode == 'text' || !graphical) {
    final local = list.hosts.where((h) => h.host == null).firstOrNull;
    if (local != null && local.launchers.isNotEmpty) {
      return _newText(local);
    }
  }
  return termsTarget(mode: mode, list: list, apps: apps, graphical: graphical);
}
