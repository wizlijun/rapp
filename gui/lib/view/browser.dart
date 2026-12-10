// The one browser on a phone or tablet (built-in browser spec §16): the reader, the viewer, copies and web pages are pages of
// one stack on the navigator they were opened on. Opening while it is open puts the page on top; 返回, the system's back and
// the edge swipe take one page; 「完成」 takes them all; past [browserCap] pages the bottom one goes, and its view with it.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

/// The most pages the stack holds (§16, 1).
const browserCap = 20;

/// The browser's pages on one navigator, bottom first.
class BrowserStack {
  BrowserStack._(this._nav);

  static final _stacks = Expando<BrowserStack>('BrowserStack');

  /// The one of [nav].
  static BrowserStack of(NavigatorState nav) => _stacks[nav] ??= BrowserStack._(nav);

  final NavigatorState _nav;
  final _pages = <_BrowserRoute>[];

  /// How many pages there are.
  int get depth => _pages.length;
  bool get open => _pages.isNotEmpty;

  /// Puts [page] on top; done when it leaves, whichever way.
  Future<void> push(WidgetBuilder page) {
    final route = _BrowserRoute(this, page);
    _pages.add(route);
    final left = _nav.push(route);
    if (_pages.length > browserCap) _nav.removeRoute(_pages.first);
    return left;
  }

  /// Puts [page] where [old] is, which need not be on top. The Future of [old] ends.
  void replace(Route<dynamic> old, WidgetBuilder page) {
    final route = _BrowserRoute(this, page);
    final at = old is _BrowserRoute ? _pages.indexOf(old) : -1;
    _pages.insert(at < 0 ? _pages.length : at, route);
    _nav.replace(oldRoute: old, newRoute: route);
  }

  /// Takes every page: the ones below at once, the top one as a page leaves.
  void done() {
    if (_pages.isEmpty) return;
    final top = _pages.last;
    for (final r in _pages.sublist(0, _pages.length - 1)) {
      _nav.removeRoute(r);
    }
    if (top.isCurrent) {
      _nav.pop();
    } else if (top.isActive) {
      _nav.removeRoute(top);
    }
  }

  /// Whether [route] is one of its pages.
  bool holds(Route<dynamic> route) => route is _BrowserRoute && _pages.contains(route);

  void _forget(_BrowserRoute r) => _pages.remove(r);
}

/// A page of the stack; off its books once it has left (popped, removed or replaced) or gone.
class _BrowserRoute extends MaterialPageRoute<void> {
  _BrowserRoute(this._stack, WidgetBuilder builder) : super(builder: builder);
  final BrowserStack _stack;

  @override
  void didComplete(void result) {
    _stack._forget(this);
    super.didComplete(result);
  }

  @override
  void dispose() {
    _stack._forget(this);
    super.dispose();
  }
}

/// The web view takes every touch on it at once: it scrolls and taps itself, and nothing of Flutter's is under it.
final _gestures = <Factory<OneSequenceGestureRecognizer>>{Factory(EagerGestureRecognizer.new)};

/// The native view of a page of the browser ([viewType]: `rapp/reader`, `rapp/web`, …), made with [params]; [created] once
/// it is there. iOS and Android only.
Widget platformPane(String viewType, Map<String, Object?> params, {VoidCallback? created}) => Platform.isIOS
    ? UiKitView(
        viewType: viewType,
        creationParams: params,
        creationParamsCodec: const StandardMessageCodec(),
        gestureRecognizers: _gestures,
        onPlatformViewCreated: (_) => created?.call(),
      )
    : AndroidView(
        viewType: viewType,
        creationParams: params,
        creationParamsCodec: const StandardMessageCodec(),
        gestureRecognizers: _gestures,
        onPlatformViewCreated: (_) => created?.call(),
      );

/// Puts [page] on top of the browser of the navigator of [context], opening it if it is not; done when the page leaves.
Future<void> openInBrowser(BuildContext context, WidgetBuilder page) => BrowserStack.of(Navigator.of(context)).push(page);

/// A page [route] of the browser of the navigator of [context] that cannot be any more and is not on top: [page] is made in
/// its place; one that is not the browser's just leaves.
void makeAgain(BuildContext context, Route<dynamic> route, WidgetBuilder page) {
  final nav = Navigator.of(context);
  final stack = BrowserStack.of(nav);
  if (stack.holds(route)) {
    stack.replace(route, page);
  } else {
    nav.removeRoute(route);
  }
}

/// 「完成」: closes the browser of the navigator of [context], back to where it was opened.
void closeBrowser(BuildContext context) => BrowserStack.of(Navigator.of(context)).done();
