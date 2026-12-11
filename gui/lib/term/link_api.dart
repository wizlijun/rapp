import '../state/share_link_doc.dart' show ShareLinkDoc;
import 'files_api.dart';

/// A link made for a file: its address, when it stops working (null: never), and whether it took the place of an earlier one.
class Linked {
  const Linked(this.url, {this.expiresAt, this.updated = false});
  final String url;
  final int? expiresAt;
  final bool updated;
}

/// Why no link was made, in the device's word; [name] is the file it was about, when the device said.
class LinkError extends FileError {
  const LinkError(super.why, {this.name});
  final String? name;
}

abstract class LinkApi {
  /// Has [device] make a link for [path] (of session [term]) with [settings] (`base`, `key`, `days`). Fails with a [FileError]
  /// or [LinkError]; a reply without a `url` is `bad reply`.
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings});
}

/// What a menu needs to make a link for one file.
class ShareLinkTarget {
  const ShareLinkTarget({required this.api, required this.doc, required this.device, this.term, required this.path});
  final LinkApi api;
  final ShareLinkDoc doc;
  final String device;
  final String? term;
  final String path;

  ShareLinkTarget withPath(String path) => ShareLinkTarget(api: api, doc: doc, device: device, term: term, path: path);
}

/// The link of a reply; a reply without a url is `bad reply`.
Linked linkedIn(Map<String, dynamic> m) => switch (m) {
      {'url': final String url} when url.isNotEmpty =>
        Linked(url, expiresAt: (m['expires_at'] as num?)?.toInt(), updated: m['updated'] == true),
      _ => throw const FileError('bad reply'),
    };
