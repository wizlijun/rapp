// A copy page of the built-in browser on a phone or tablet (built-in browser spec §16): a web page got from another device,
// in its own web view (`rapp/copy`, which serves it what it uses from its own directory), under the app's bar (DocBar). The
// view tells where it is (WebState), a tapped address (PageUrl), or that it cannot be (PageFailed). 返回 goes back in the
// page while it can, then takes the page, as on a web page.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../ui/tokens.dart';
import 'browser.dart';
import 'doc_actions.dart';
import 'share_link.dart' show shareMenu;
import 'show_copy.dart';
import 'viewer_page.dart' show KeepKeys;
import 'web_page.dart';
import '../ui/alert_marks.dart';
import '../ui/say_bar.dart';

/// Makes a copy page's platform view with its creation [params] (`id`, `path`). Tests put their own in.
@visibleForTesting
Widget Function(Map<String, Object?> params) copyView = (params) => platformPane('rapp/copy', params);

var _made = 0;

class CopyPage extends StatefulWidget {
  const CopyPage(this.file, {super.key, required this.channel});

  /// The copy, a web page ([ViewKind.html]).
  final ViewFile file;
  final MobileChannel channel;

  @override
  State<CopyPage> createState() => _CopyPageState();
}

class _CopyPageState extends State<CopyPage> {
  final _id = 'c${DateTime.now().microsecondsSinceEpoch}-${_made++}';
  late final StreamSubscription<PageEvent> _events;
  var _canBack = false;

  /// Its creation parameters, made once: the view is not made again when the page is built again.
  late final Map<String, Object?> _params = {'id': _id, 'path': widget.file.path};

  MobileChannel get _ch => widget.channel;

  @override
  void initState() {
    super.initState();
    _events = _ch.pageEvents.where((e) => e.id == _id).listen(_on);
  }

  @override
  void dispose() {
    unawaited(_events.cancel());
    super.dispose();
  }

  void _tell(String text) {
    if (mounted) sayBar(ScaffoldMessenger.of(context), text);
  }

  void _on(PageEvent e) {
    if (!mounted) return;
    switch (e) {
      case WebState(:final canBack):
        setState(() => _canBack = canBack);
      case PageUrl(:final url):
        final f = widget.file;
        unawaited(openLink(context, url, device: f.deviceName, deviceId: f.device, channel: _ch));
      case PageFailed():
        // The page on top leaves and the system opens the file; any other is made again where it stands (on Android every
        // page's process ends at once: [leaveFailed]). Once only: a second word comes while it is still going.
        final bar = ScaffoldMessenger.maybeOf(context);
        final route = ModalRoute.of(context);
        if (route == null || !route.isActive) return;
        final file = widget.file;
        final w = context.phoneWords;
        if (!leaveFailed(context, route, (_) => CopyPage(file, channel: _ch))) return;
        unawaited(openBySystem(file.path, channel: _ch).catchError((_) {
          if (bar != null && bar.mounted) sayBar(bar, w.viewNotOpened);
        }));
      case _:
        break;
    }
  }

  Future<void> _share() => shareMenu(context, file: _shareFile, link: widget.file.link);

  Future<void> _shareFile() async {
    try {
      await _ch.share(widget.file.path);
    } catch (_) {
      if (mounted) _tell(context.phoneWords.viewNotShared);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final stale = widget.file.staleLine;
    return PopScope(
      canPop: !_canBack,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) unawaited(_ch.pageBack(_id).catchError((_) {}));
      },
      child: Scaffold(
        backgroundColor: t.bg,
        body: KeepKeys(
          child: SafeArea(
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              DocBar(title: nameOf(widget.file.source), onBack: () => Navigator.of(context).maybePop(), items: [
                DocBarItem(DocAction.share, _share),
              ], onDone: () => closeBrowser(context)),
              if (stale != null)
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
                  child: alertText(context, stale, style: Theme.of(context).textTheme.bodyMedium),
                ),
              Expanded(child: copyView(_params)),
            ]),
          ),
        ),
      ),
    );
  }
}
