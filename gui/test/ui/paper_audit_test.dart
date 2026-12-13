// SF-261213-10 acceptance: on the seven screens of paper_screens.dart in Paper, nothing see-through, no shadow, no
// gradient, no frame or rule under 2 px, words only in Paper's colours, colour words bold (see paper_audit.dart for
// what is walked and what is not).
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/tokens.dart';

import 'paper_audit.dart';
import 'paper_screens.dart';

void main() {
  // The check is not empty-handed: on Carbon (1 px frames, see-through tints, glows) it finds faults.
  testWidgets('the check finds faults where there are some (Carbon overview)', (tester) async {
    final s = paperScreens().firstWhere((s) => s.name == 'overview');
    await s.pump(tester, RappTheme.westworld);
    final faults = paperAudit(tester);
    // ignore: avoid_print
    print('carbon overview (control): ${faults.length} faults, e.g. ${faults.take(3).join(' | ')}');
    expect(faults, isNotEmpty);
  });

  for (final s in paperScreens()) {
    testWidgets('Paper draws nothing it must not: ${s.name}', (tester) async {
      await s.pump(tester, RappTheme.paper);
      final faults = paperAudit(tester);
      // ignore: avoid_print
      print('${s.name}: ${faults.length} faults${faults.isEmpty ? '' : '\n  ${faults.join('\n  ')}'}');
      expect(faults, isEmpty, reason: s.name);
    });
  }
}
