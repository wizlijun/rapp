/// The 资源 page: the files of other devices that are kept on this phone (session-resources spec §6.5).
library;

import 'package:flutter/material.dart';

import '../files/from_list.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart' show ControlMetrics;
import 'phone_nav.dart';
import 'widgets.dart';
import '../l10n/words.dart';

class FilesPage extends StatelessWidget {
  const FilesPage({super.key, required this.state, required this.nav});
  final MainState state;
  final PhoneNav nav;

  @override
  Widget build(BuildContext context) => PhonePage(
        title: context.phoneWords.sheetFiles,
        onBack: nav.home,
        child: ControlMetrics(
          minHeight: phoneTap,
          gap: 12,
          // The names of the devices can change.
          child: ListenableBuilder(listenable: state, builder: (_, _) => FromList(state: state, phone: true)),
        ),
      );
}
