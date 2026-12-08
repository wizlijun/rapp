// The files versions up to 0.15.147 wrote, for tests of what is read from them.
import 'dart:convert';
import 'dart:io';

import 'package:rapp/state/keyed_doc.dart';
import 'package:rapp/state/workspace_sync.dart';
import 'package:rapp/ui/workspace_store.dart';

/// `shared/workspace.json` (version 1).
void saveWorkspace(String dir, Workspace w) {
  Directory(dir).createSync(recursive: true);
  File('$dir/workspace.json').writeAsStringSync(const JsonEncoder.withIndent('  ').convert(w.toJson()));
}

/// `devices/<id>/workspace.json`.
void saveDeviceWorkspace(String dir, int at, Workspace w) {
  Directory(dir).createSync(recursive: true);
  final d = KeyedDoc()..stamp(workspaceItems(w), at);
  File('$dir/workspace.json').writeAsStringSync(jsonEncode({'at': at, 'doc': d.toJson()}));
}
