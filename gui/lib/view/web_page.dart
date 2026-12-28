// A web page of the built-in browser on a phone or tablet (built-in browser spec §16): the app's bar (DocBar) over the page's
// own web view (`rapp/web`), which tells where it is (WebState), a sentence for the person (WebTell), or that it cannot be
// (PageFailed). 返回 goes back in the page while it can, then takes the page, as the system's back and the edge swipe do.
// [openLink] is the one way in for an address: what this browser does not open goes to the system's.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';

import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../l10n/words.dart';
import '../loopback_http.dart';
import '../mobile_channel.dart';
import '../shares.dart';
import '../system_open.dart';
import '../term/lease.dart';
import '../ui/tokens.dart';
import 'browser.dart';
import 'doc_actions.dart';
import 'viewer_page.dart' show KeepKeys;
import '../ui/say_bar.dart';

/// Whether this platform has the browser; elsewhere addresses go to the system's (and web pages that are files: the reader
/// asks it too). Tests put their own in.
bool browserHere = Platform.isIOS || Platform.isAndroid;

/// Makes a web page's platform view with its creation [params] (`id`, `url`). Tests put their own in.
@visibleForTesting
Widget Function(Map<String, Object?> params) webView = (params) => platformPane('rapp/web', params);

/// Opens an address in this device's own browser.
@visibleForTesting
Future<void> Function(String url) systemBrowser = openUrl;

/// Who leases a port of another device for a link to that device's own address (localhost-lease spec); null: nobody
/// here can. Set at start; tests put their own in.
LeaseApi? linkLeases;

/// This device's id; null while it is not known. Set at start; tests put their own in.
String? Function() thisDeviceId = () => null;

/// The leases on their way, as `'<device id>:<port>'`: a second tap on the link meanwhile does nothing.
final _leasing = <String>{};

/// What is said while a port is leased: it can take seconds. In [words]' language, else [phoneWordsNow].
String leasingWords(int port, {PhoneL10n? words}) => (words ?? phoneWordsNow).viewLeasing('$port');

/// The bar's title for [url]: its host without a leading `www.`; [url] itself when it has none.
String webTitle(String url) {
  final host = Uri.tryParse(url)?.host ?? '';
  if (host.isEmpty) return url;
  return host.toLowerCase().startsWith('www.') ? host.substring(4) : host;
}

/// What is said when an address is [device]'s own (§7.3); [device] '' when its name is not known. In [words]' language,
/// else [phoneWordsNow].
String loopbackWords(String device, {PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  return device.isNotEmpty ? w.viewLoopbackOn(device) : w.viewLoopback;
}

/// Opens [url]: http and https in the browser on a phone or tablet, as a page on top of it; what else, and every address on
/// a computer, in the system's browser. [device]: the display name of the device it came from ('' when not known), null
/// when it is this one's; [deviceId]: that device's id, and [term] its terminal the link was tapped in (when known).
/// An address that is another device's own is leased from it first, on a computer too (localhost-lease spec): the
/// link opens on the port it is reached on here, or nothing opens and the person is told why. When it cannot be leased
/// (no id, nobody to ask), on a phone or tablet it is not opened. Done when the page leaves.
Future<void> openLink(BuildContext context, String url,
    {String? device, String? deviceId, String? term, MobileChannel? channel}) async {
  final uri = Uri.tryParse(url);
  if (uri == null || (uri.scheme != 'http' && uri.scheme != 'https')) return systemBrowser(url);
  final known = deviceId != null && deviceId.isNotEmpty;
  final another = device != null && !(known && deviceId == thisDeviceId());
  final leases = linkLeases;
  // A share number is the same address on every device: nothing to lease.
  if (another && known && leases != null && !isSharePort(uri.port) && loopbackOf(url) != null) {
    final key = '$deviceId:${uri.port}';
    if (!_leasing.add(key)) return;
    final bar = ScaffoldMessenger.maybeOf(context);
    // Said at once, over what was said before, and taken away when the answer is there.
    bar
      ?..clearSnackBars()
      ..removeCurrentSnackBar();
    final waiting = sayBar(bar, leasingWords(uri.port, words: context.phoneWords), duration: const Duration(seconds: 30));
    var shown = waiting != null;
    unawaited(waiting?.closed.then((_) => shown = false));
    final ({String? url, String? notice}) r;
    try {
      r = await leaseLink(leases, url: url, device: deviceId, deviceName: device, term: term);
    } finally {
      _leasing.remove(key);
      if (shown) bar?.hideCurrentSnackBar();
    }
    // Said once the page is there, so that it shows over it.
    void tell() {
      if (r.notice case final n?) sayBar(bar, n);
    }

    final to = r.url;
    if (to == null || (browserHere && !context.mounted)) return tell();
    if (!browserHere) {
      tell();
      return systemBrowser(to);
    }
    final page = openInBrowser(context, (_) => WebPage(to, channel: channel ?? mobileChannel));
    tell();
    return page;
  }
  if (!browserHere) return systemBrowser(url);
  // A share number is the same address on every device, this one's hub too: it is opened here like any page.
  if (another && isLoopbackHost(uri.host) && !isSharePort(uri.port)) return _anotherDevicesOwn(context, device);
  return openInBrowser(context, (_) => WebPage(url, channel: channel ?? mobileChannel));
}

/// An address that is the device's of [device] itself, on a phone or tablet, when its port cannot be leased: the person
/// is told it cannot be opened here.
void _anotherDevicesOwn(BuildContext context, String device) =>
    sayBar(ScaffoldMessenger.maybeOf(context), loopbackWords(device, words: context.phoneWords));

var _made = 0;

class WebPage extends StatefulWidget {
  const WebPage(this.url, {super.key, required this.channel});

  /// The address it opens with.
  final String url;
  final MobileChannel channel;

  @override
  State<WebPage> createState() => _WebPageState();
}

class _WebPageState extends State<WebPage> {
  final _id = 'w${DateTime.now().microsecondsSinceEpoch}-${_made++}';
  late final StreamSubscription<PageEvent> _events;

  /// Where the page is now: the last WebState's address, else the one it opened with.
  late String _url = widget.url;
  var _canBack = false;
  var _canForward = false;

  /// Its creation parameters, made once: the view is not made again when the page is built again.
  late final Map<String, Object?> _params = {'id': _id, 'url': widget.url};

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
      case WebState(:final url, :final canBack, :final canForward):
        setState(() {
          _url = url;
          _canBack = canBack;
          _canForward = canForward;
        });
      case WebTell(:final text):
        _tell(text);
      case PageFailed():
        // The page on top leaves and the system's browser opens where it was; any other is made again where it stands (on
        // Android every page's process ends at once: [leaveFailed]). Once only: a second word comes while it is still going.
        final route = ModalRoute.of(context);
        if (route == null || !route.isActive) return;
        final url = _url;
        if (leaveFailed(context, route, (_) => WebPage(url, channel: _ch))) unawaited(systemBrowser(url));
      case _:
        break;
    }
  }

  Future<void> _share() async {
    try {
      await _ch.shareUrl(_url);
    } catch (_) {
      if (mounted) _tell(context.phoneWords.viewNotShared);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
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
              DocBar(title: webTitle(_url), onBack: () => Navigator.of(context).maybePop(), items: [
                DocBarItem(DocAction.forward,
                    _canForward ? () => unawaited(_ch.pageForward(_id).catchError((_) {})) : null),
                DocBarItem(DocAction.browser, () => unawaited(systemBrowser(_url))),
                DocBarItem(DocAction.share, _share),
              ], onDone: () => closeBrowser(context)),
              Expanded(child: webView(_params)),
            ]),
          ),
        ),
      ),
    );
  }
}
