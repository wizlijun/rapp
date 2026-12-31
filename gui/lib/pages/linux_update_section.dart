import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../linux_update.dart';
import '../ui/controls.dart';

enum _Fail { check, browser }

/// Available even with no local hosting service. Installation belongs to pacman.
class LinuxUpdateSection extends StatefulWidget {
  const LinuxUpdateSection({
    super.key,
    required this.openPage,
    this.check = checkLinuxRelease,
    this.version = linuxBuildVersion,
  });
  final Future<void> Function(String) openPage;
  final Future<LinuxRelease> Function() check;
  final String version;

  @override
  State<LinuxUpdateSection> createState() => _LinuxUpdateSectionState();
}

class _LinuxUpdateSectionState extends State<LinuxUpdateSection> {
  bool _busy = false;
  LinuxRelease? _release;
  // What went wrong last: words are made at build time, in the app's language.
  _Fail? _error;

  Future<void> _check() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final release = await widget.check();
      if (mounted) setState(() => _release = release);
    } catch (_) {
      if (mounted) setState(() => _error = _Fail.check);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _open(String page) async {
    try {
      await widget.openPage(page);
    } catch (_) {
      if (mounted) setState(() => _error = _Fail.browser);
    }
  }

  @override
  Widget build(BuildContext context) {
    final release = _release;
    final order = release == null
        ? null
        : compareLinuxVersions(release.version, widget.version);
    final older = order != null && order < 0;
    final w = context.pagesWords;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(w.updateTitle, style: const TextStyle(fontWeight: FontWeight.w600)),
        Text(w.linuxUpdateCurrent(widget.version)),
        if (_busy) Text(w.linuxUpdateChecking),
        if (release != null)
          Text(
            !release.hasLinuxAsset
                ? w.linuxUpdateNoAsset(release.version)
                : older
                ? w.linuxUpdateOlder(release.version)
                : order == 0 && release.newest != null
                ? w.linuxUpdateBehind(release.version, release.newest!)
                : order == 0
                ? w.linuxUpdateLatest(release.version)
                : w.linuxUpdateNewer(release.version),
          ),
        if (_error case final e?) Text(switch (e) {
          _Fail.check => w.linuxUpdateNoCheck,
          _Fail.browser => w.linuxUpdateNoBrowser,
        }),
        Wrap(
          spacing: 8,
          children: [
            RappButton.secondary(
              label: w.updateCheck,
              onPressed: _busy ? null : _check,
            ),
            RappButton.secondary(
              label: w.linuxUpdatePage,
              onPressed: () => _open(release?.page ?? linuxReleasePage),
            ),
            if (!older && release?.package != null)
              RappButton.secondary(
                label: w.linuxUpdatePackage,
                onPressed: () => _open(release!.package!),
              ),
            if (!older && release?.archive != null)
              RappButton.secondary(
                label: w.linuxUpdatePortable,
                onPressed: () => _open(release!.archive!),
              ),
          ],
        ),
      ],
    );
  }
}
