import 'package:flutter/material.dart';

import '../host_profile_model.dart';
import '../l10n/words.dart';
import 'host_avatar.dart';
import 'host_settings_page.dart';
import 'tokens.dart';

/// The mark of the Host Agent terminal: the one the Host component looks after. With the device it is on ([deviceId])
/// and [HostProfiles] above it, it asks for the Host's profile (at most every 10 minutes), shows the Host's picture
/// when it has one, and a tap opens its settings (Host settings spec §2).
class HostBadge extends StatelessWidget {
  const HostBadge({super.key, this.deviceId});

  /// The device the Host is on; null when not known yet: then the mark only shows.
  final String? deviceId;

  @override
  Widget build(BuildContext context) {
    final id = deviceId;
    final profiles = HostProfilesScope.maybeOf(context);
    if (id == null || profiles == null) return Semantics(label: 'Host', excludeSemantics: true, child: _word(context));
    profiles.touch(id);
    final p = profiles.profileOf(id);
    final bytes = profiles.avatarOf(id);
    void open() => openHostSettings(context, id);
    return Semantics(
      button: true,
      label: p == null ? context.uiAWords.hostBadgeSettings : context.uiAWords.hostBadgeSettingsOf(p.name),
      excludeSemantics: true,
      onTap: open,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: open,
          child: p != null && bytes != null ? HostAvatar(name: p.name, id: id, bytes: bytes, size: 20) : _word(context),
        ),
      ),
    );
  }

  Widget _word(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.labelSmall ?? const TextStyle(fontSize: 11);
    return Container(
      key: const Key('host-badge'),
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
      decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(4)),
      child: Text('Host', maxLines: 1, style: style.copyWith(color: t.muted, fontWeight: FontWeight.w600)),
    );
  }
}
