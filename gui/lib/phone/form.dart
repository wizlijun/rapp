/// Swaps the Pad shell and the phone shell on one shared [MainState] (V1b, F1, F5, F9 to F14).
library;

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../ui/fullscreen.dart' show foldedShortSide;
import '../ui/main_state.dart';
import '../ui/unlock.dart' show unlockDialogRoute;
import 'landing.dart';

enum UiForm { pad, phone }

/// Whether the desktop entry wraps the main window in the form switch (a dev flag; iOS always does).
bool phoneFormWanted(Map<String, String> env) => env['RAPP_PHONE_FORM'] == '1';

UiForm formOf(Size s) => s.shortestSide < foldedShortSide ? UiForm.phone : UiForm.pad;

/// Tentative 250 ms; not under 100 ms (back on the Pad it adds the ResizePolicy's 300 ms, F11 wants 400).
const phoneFormSettle = Duration(milliseconds: 250);

/// The manual state of the form switch: the user asked for the Pad form on a wide phone window (memory only).
class FormChoice extends ChangeNotifier {
  bool _padWanted = false, _canWantPad = false, _showsPhoneButton = false;

  bool get padWanted => _padWanted;

  /// The phone form is shown and the window is at least [foldedShortSide] wide (set by [FormSwitch]).
  bool get canWantPad => _canWantPad;

  /// The Pad form is shown because [padWanted] made it so (set by [FormSwitch]).
  bool get showsPhoneButton => _showsPhoneButton;

  /// Only where 「平板」 is offered ([canWantPad]); elsewhere the wish would wait and swap on a later rotation.
  void wantPad() {
    if (_canWantPad) _setWanted(true);
  }
  void wantPhone() => _setWanted(false);

  void _setWanted(bool v) {
    if (_padWanted == v) return;
    _padWanted = v;
    notifyListeners();
  }

  void _notify() => notifyListeners();

  void _setShown({required bool canWantPad, required bool showsPhoneButton}) {
    if (_canWantPad == canWantPad && _showsPhoneButton == showsPhoneButton) return;
    _canWantPad = canWantPad;
    _showsPhoneButton = showsPhoneButton;
    notifyListeners();
  }
}

/// The form to show: the automatic rule's, unless it says phone, [padWanted] and the window is wide enough.
UiForm targetForm(Size size, {required bool padWanted}) {
  if (formOf(size) == UiForm.pad) return UiForm.pad;
  return padWanted && size.width >= foldedShortSide ? UiForm.pad : UiForm.phone;
}

class FormSwitch extends StatefulWidget {
  const FormSwitch({
    super.key,
    required this.state,
    required this.pad,
    required this.phone,
    this.settle = phoneFormSettle,
    this.onFold,
    this.entered,
    this.waiting,
    this.isWaiting,
    this.choice,
    this.here,
    this.onForm,
  }) : assert(settle >= const Duration(milliseconds: 100), 'F11: back on the Pad the settle adds to the 300 ms policy');

  final MainState state;
  final WidgetBuilder pad, phone;
  final Duration settle;

  /// Called with where the phone form starts, when switching to it (the phone's navigation takes it).
  final void Function(({PhoneScreen screen, String? cameFrom}) landing)? onFold;

  /// The session entered on the phone; read when switching back to the Pad.
  final String? Function()? entered;

  /// How many things wait for the user, and whether the session [key] is one of them; both read when folding.
  final int Function()? waiting;
  final bool Function(String key)? isWaiting;

  /// The manual pad state; null keeps the automatic rule only.
  final FormChoice? choice;

  /// The session the phone is in now (null: the home page or another page); read on a manual switch to the Pad.
  final String? Function()? here;

  /// Called with the form on the first frame and after each swap.
  final void Function(UiForm form)? onForm;

  @override
  State<FormSwitch> createState() => _FormSwitchState();
}

class _FormSwitchState extends State<FormSwitch> with WidgetsBindingObserver {
  UiForm? _form;
  Size? _size;
  Timer? _timer;
  late FormChoice _choice = widget.choice ?? FormChoice();
  bool _quiet = false;

  /// The last window size seen while resumed; the manual pad is judged against it, never a transitional size (R2).
  Size? _resumedSize;
  PadSpot _spot = const PadSpot(overview: false, key: null);

  /// A window size reported while the app is not resumed can be a transitional one (R2): never acted on.
  bool get _resumed {
    final s = WidgetsBinding.instance.lifecycleState;
    return s == null || s == AppLifecycleState.resumed;
  }

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _choice.addListener(_choiceChanged);
  }

  @override
  void didUpdateWidget(FormSwitch old) {
    super.didUpdateWidget(old);
    if (widget.choice != old.choice) {
      _choice.removeListener(_choiceChanged);
      _choice = widget.choice ?? FormChoice();
      _choice.addListener(_choiceChanged);
    }
  }

  /// A button tap swaps at once, without the settle.
  void _choiceChanged() {
    if (_quiet || !mounted || _form == null || _size == null) return;
    final target = targetForm(_size!, padWanted: _choice.padWanted);
    if (target == _form) return;
    _timer?.cancel();
    _swapTo(target, manual: true);
  }

  /// Tells the button flags and [FormSwitch.onForm] where the frame ended up.
  void _publish({bool report = false}) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _form == null || _size == null) return;
      final phone = _form == UiForm.phone;
      _quiet = true;
      _choice._setShown(
        canWantPad: phone && _size!.width >= foldedShortSide,
        showsPhoneButton: !phone && _choice.padWanted && formOf(_size!) == UiForm.phone,
      );
      _quiet = false;
      if (report) widget.onForm?.call(_form!);
    });
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _timer?.cancel();
    _choice.removeListener(_choiceChanged);
    super.dispose();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final size = MediaQuery.sizeOf(context);
    if (_form == null) {
      // The first frame takes the form at once.
      _size = _resumedSize = size;
      _form = targetForm(size, padWanted: _choice.padWanted);
      _publish(report: true);
      // Its side effects wait for the frame to end: listeners of MainState rebuild above this widget (F13).
      if (_form == UiForm.phone) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted && _form == UiForm.phone) _fold();
        });
      }
      return;
    }
    if (size == _size) return;
    _size = size;
    if (_resumed) _clearManual();
    _publish();
    _judge();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState s) {
    if (s == AppLifecycleState.resumed) {
      _clearManual();
      _publish();
      _judge();
    } else {
      _timer?.cancel();
    }
  }

  /// The manual pad ends when the automatic rule changes its mind or the window turns narrow (settled as usual).
  void _clearManual() {
    final old = _resumedSize, size = _size;
    _resumedSize = size;
    if (old == null || size == null || !_choice.padWanted) return;
    if (formOf(size) != formOf(old) || size.width < foldedShortSide) {
      _choice._padWanted = false;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _quiet = true;
        if (mounted) _choice._notify();
        _quiet = false;
      });
    }
  }

  /// Starts (or restarts) the settle timer when the size's form differs; a size back on this side cancels it.
  void _judge() {
    _timer?.cancel();
    if (!_resumed || targetForm(_size!, padWanted: _choice.padWanted) == _form) return;
    _timer = Timer(widget.settle, _settled);
  }

  void _settled() {
    if (!mounted || !_resumed) return;
    final target = targetForm(_size!, padWanted: _choice.padWanted);
    if (target == _form) return;
    _swapTo(target);
  }

  void _swapTo(UiForm target, {bool manual = false}) {
    // On a window the automatic rule makes a Pad, the manual state has nothing to say (no dead 「手机」 button).
    if (target == UiForm.pad && formOf(_size!) == UiForm.pad && _choice.padWanted) {
      _choice._padWanted = false;
      _quiet = true;
      _choice._notify();
      _quiet = false;
    }
    if (target == UiForm.phone) {
      _fold(closeMenus: true);
    } else {
      _unfold(manual: manual);
    }
    // F9: the old shell goes first, one frame with neither, then the new one. Mounted in the same frame, the new
    // shell's writing panel would attach before the old one let go of the session's draft and caret.
    setState(() {
      _form = target;
      _between = true;
    });
    _publish(report: true);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _between) setState(() => _between = false);
      // M1: a password dialog closed with the old form is asked again once the new form listens.
      final device = _unlockClosed;
      _unlockClosed = null;
      if (device != null) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted) widget.state.askUnlockAgain(device);
        });
      }
    });
  }

  /// The device of a password dialog the last swap closed.
  String? _unlockClosed;

  /// Closes every route above the first (the old form's menus, sheets and dialogs), noting a password dialog.
  void _closeRoutes() {
    Navigator.maybeOf(context, rootNavigator: true)?.popUntil((r) {
      final a = r.settings.arguments;
      if (!r.isFirst && r.settings.name == unlockDialogRoute && a is String) _unlockClosed = a;
      return r.isFirst;
    });
  }

  /// The one frame between two shells (see [_settled]).
  bool _between = false;

  void _fold({bool closeMenus = false}) {
    final s = widget.state;
    final inSession = !s.overview && s.currentKey != null;
    _spot = PadSpot(overview: s.overview, key: s.currentKey);
    // Menus and dialogs of the Pad form do not come back (F13).
    if (closeMenus) _closeRoutes();
    final key = _spot.key;
    final landing = foldLanding(
      spot: _spot,
      padInSession: inSession,
      waiting: widget.waiting?.call() ?? 0,
      cameFromIsWaiting: key != null && (widget.isWaiting?.call(key) ?? false),
    );
    s.setPhone(form: true, inSession: landing.screen == PhoneScreen.session);
    widget.onFold?.call(landing);
  }

  void _unfold({bool manual = false}) {
    final s = widget.state;
    // A tap looks at where the phone is now, not at where the Pad was.
    final here = widget.here?.call();
    final ({bool overview, String? key}) spot = manual
        ? (overview: here == null, key: here)
        : unfoldLanding(spot: _spot, phoneEntered: widget.entered?.call());
    // Sheets and dialogs of the phone form do not stay above the Pad (R21).
    _closeRoutes();
    // The Pad's stage size goes through the policy after the old one was judged once, so at most one resize goes out.
    s.setPhone(form: false);
    final key = spot.key;
    if (spot.overview) {
      if (!s.overview) s.toggleOverview();
    } else if (key != null && s.entries.any((e) => e.key == key)) {
      s.select(key);
    }
  }

  @override
  Widget build(BuildContext context) => _between
      ? const SizedBox.expand()
      : _form == UiForm.phone
          ? widget.phone(context)
          : widget.pad(context);
}
