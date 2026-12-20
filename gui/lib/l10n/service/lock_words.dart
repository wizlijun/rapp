// App lock, wipe leftovers, the remote computer's paste and clipboard words, Windows speech, in the app's language (i18n spec §2.3).
import 'service_args.dart';
import 'service_l10n.dart';

/// [code] filled with [args] in [w]'s language; null for a code this area does not have.
String? lockWord(ServiceL10n w, String code, Map<String, Object?> args) => switch (code) {
  'lock_no_id' => w.svcLockNoId,
  'lock_stays_public' => w.svcLockStaysPublic,
  'lock_already_set' => w.svcLockAlreadySet,
  'lock_pin_length' => w.svcLockPinLength,
  'lock_needs_pin' => w.svcLockNeedsPin,
  'lock_short_pin' => w.svcLockShortPin,
  'wipe_no_marker' => w.svcWipeNoMarker(argText(args, 'error')),
  'wipe_not_deleted' => w.svcWipeNotDeleted(argText(args, 'path'), argText(args, 'error')),
  'wipe_marker_unreadable' => w.svcWipeMarkerUnreadable(argText(args, 'path'), argText(args, 'error')),
  'wipe_marker_broken' => w.svcWipeMarkerBroken(argText(args, 'path')),
  _ => null,
};
