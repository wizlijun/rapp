// 布局 as a synced document (sync spec §7.2, layout spec §6.11): the merge is the layout spec's per-key one
// (`mergePanes`). The local `at` rides in panes.json as `at`; the center gets only layouts, order and deletes.
import '../l10n/root/root_now.dart';
import '../layout/layout_controller.dart';
import '../layout/layout_store.dart';
import 'doc_sync.dart';

class PanesSyncDoc extends SyncedDoc {
  PanesSyncDoc(this.layout, {this.onAdopt});

  LayoutControl Function() layout;

  /// The layouts were replaced from the service: the app redraws.
  void Function()? onAdopt;

  @override
  String get name => 'panes';
  @override
  String get label => rootNow.panesSyncLabel;

  @override
  int get at {
    final v = layout().panes.extra['at'];
    return v is int ? v : 0;
  }

  @override
  Object? get data => layout().panes.toSynced();

  /// The layouts changed here (LayoutControl.onPanesChanged).
  void saved() {
    layout().panes.extra['at'] = stamp?.call() ?? DateTime.now().millisecondsSinceEpoch;
    onChange?.call();
  }

  @override
  void adopt(int at, Object? data) {
    final p = PanesDoc.fromJson(data);
    if (p == null) return;
    final l = layout();
    p.extra = {...l.panes.extra, 'at': at};
    l.replacePanes(p);
    onAdopt?.call();
  }

  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) {
    final a = PanesDoc.fromJson(mine) ?? PanesDoc(), b = PanesDoc.fromJson(theirs) ?? PanesDoc();
    return mergePanes(a, b).toSynced();
  }

  @override
  bool readable(Object? data) => data is Map && data['layouts'] is List;
}
