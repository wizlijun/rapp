// One kind of data kept in step with the center service (sync spec §5): StateSync attaches every part when it
// connects, detaches them when it cannot, and hands each the watch pushes. Each part says how far along each of its
// items is, for the 中心服务 section (§7.4).
import 'package:flutter/foundation.dart';

import 'state_link.dart';

/// How one item stands: in step with the service, changed here and not sent yet, only on this device (no service),
/// only on this device because the service is too old for it, or a service that cannot be reached now.
enum SyncState { synced, pending, local, old, waiting }

class SyncItem {
  const SyncItem(this.label, this.state, {this.since});

  /// What the user calls it (常用语、布局、项目和常用…).
  final String label;
  final SyncState state;

  /// For [SyncState.pending]: since when there is something not sent.
  final DateTime? since;
}

abstract class CenterPart extends ChangeNotifier {
  /// Connected to a service that answered health; [link] says what it has. Resolves when the first pass is done.
  Future<void> attach(StateLink link);

  /// No service (reachable: there is none, or it is off) or one that cannot be reached.
  void detach({required bool reachable});

  /// The link is going away for a moment (a reconnect); keep showing what was there.
  void suspend();

  /// A watch push; parts ignore what is not theirs.
  void onPush(Map<String, Object?> e);

  List<SyncItem> get items;
}
