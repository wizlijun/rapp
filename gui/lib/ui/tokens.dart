import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../store_build.dart';
import 'system_font.dart';

/// The themes. The names here are only the code's and the prefs file's; people see [themeLabel], a thing
/// each one looks like, the same word in every language (the films' names are not ours to use). Default is [RappTheme.matrix].
/// [RappTheme.bull] is Bull (SF-261213-11): Terminal's layout in the red a Chinese stock screen shows on an up day.
enum RappTheme { avatar, matrix, westworld, bull }

const themeOrder = [
  RappTheme.avatar,
  RappTheme.matrix,
  RappTheme.westworld,
  RappTheme.bull,
];

String themeLabel(RappTheme t) => switch (t) {
  RappTheme.avatar => 'Hologram', // ice blue on see-through panels
  RappTheme.matrix => 'Terminal', // an old CRT terminal: glowing green on black
  RappTheme.westworld => 'Ink', // black and white, kind to e-ink screens
  RappTheme.bull => 'Bull', // a stock screen on an up day: warm red on a deep warm black
};

/// Colour / shape tokens (design language section 4). Components read these
/// and never hard-code colours.
@immutable
class RappTokens extends ThemeExtension<RappTokens> {
  const RappTokens({
    required this.bg,
    required this.panel,
    required this.raise,
    List<Color>? float,
    required this.line,
    required this.text,
    required this.muted,
    required this.on,
    required this.accent,
    required this.accentInk,
    required this.tint,
    required this.warn,
    required this.danger,
    required this.r,
    required this.glow,
    required this.textGlow,
    required this.font,
    required this.fontFallback,
    required this.mono,
    required this.monoFallback,
    required this.monoBody,
    required this.labelSpacing,
    this.overviewArt,
    this.textSize = fallbackTextSize,
    Color? attention,
    Color? attentionInk,
    Color? fault,
    Color? select,
    this.alertShapes = false,
  })  : float = float ?? panel,
        attention = attention ?? accent,
        attentionInk = attentionInk ?? accentInk,
        fault = fault ?? accent,
        select = select ?? text;

  /// What waits for the person (需要你, 等你, 已断开); [attentionInk] reads on it as a fill. Every theme but Bull
  /// uses [accent]: there the accent is not a colour that also means "all is well".
  final Color attention, attentionInk;

  /// Something went wrong (出错, an error message); the colour scheme's error. [accent] in every theme but Bull.
  final Color fault;

  /// The frame round a picked or open thing on its raised fill; [text] in every theme but Bull.
  final Color select;

  /// Bull (SF-261213-11): red is the theme's own colour there, so a warning, an error and 需要你 are told apart by
  /// shape as well as colour: ⚠ before a warning, ✕ and a 2 px frame in [warn] round an error, a bell on a solid
  /// [attention] block for 需要你 (see alert_marks.dart). Off: they are only coloured, as they always were.
  final bool alertShapes;

  final Color bg, line, text, muted, on, accent, accentInk, tint;

  /// A device's 注意 (orange) and 危险 (red) warning level (device-load spec §6), readable on [bg].
  final Color warn, danger;

  /// One colour = solid fill; two = top-to-bottom gradient.
  final List<Color> panel, raise;

  /// What floats over the remote picture (menus, the writing panel): always opaque, since the
  /// picture under it may be any colour. Defaults to [panel] where that is opaque already.
  final List<Color> float;
  final double r;

  /// Halo around an active lamp.
  final List<BoxShadow> glow;

  /// Text glow; only MATRIX.
  final List<Shadow> textGlow;
  final String font;
  final List<String> fontFallback;
  final String mono;
  final List<String> monoFallback;

  /// Body text in the monospace font (MATRIX only).
  final bool monoBody;

  /// [base] in the monospace font.
  TextStyle monoOf(TextStyle base) => base.copyWith(fontFamily: mono, fontFamilyFallback: monoFallback);

  /// Letter spacing (em) for small headings.
  final double labelSpacing;

  /// The one text size (the system's, see [systemTextSize]); only the big dashboard numbers differ.
  final double textSize;

  /// File name of the overview's bottom-right illustration, under [themeAssetDir].
  /// Null: the theme has none.
  final String? overviewArt;

  /// The asset key of [overviewArt], or null (always in the App Store build, which does not ship the pictures).
  String? get overviewArtAsset => storeBuild || overviewArt == null ? null : '$themeAssetDir/$overviewArt';

  static RappTokens of(BuildContext context) =>
      Theme.of(context).extension<RappTokens>()!;

  BoxDecoration _box(List<Color> fill, Color? border) {
    return BoxDecoration(
      color: fill.length == 1 ? fill.first : null,
      gradient: fill.length == 2
          ? LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              colors: fill,
            )
          : null,
      borderRadius: BorderRadius.circular(r),
      border: Border.all(color: border ?? line),
    );
  }

  BoxDecoration panelBox({Color? border}) => _box(panel, border);
  BoxDecoration raiseBox({Color? border}) => _box(raise, border);
  BoxDecoration floatBox({Color? border}) => _box(float, border);

  @override
  RappTokens copyWith({Color? bg, Color? text, String? overviewArt, double? textSize}) => RappTokens(
    bg: bg ?? this.bg,
    panel: panel,
    raise: raise,
    float: float,
    line: line,
    text: text ?? this.text,
    muted: muted,
    on: on,
    accent: accent,
    accentInk: accentInk,
    tint: tint,
    warn: warn,
    danger: danger,
    r: r,
    glow: glow,
    textGlow: textGlow,
    font: font,
    fontFallback: fontFallback,
    mono: mono,
    monoFallback: monoFallback,
    monoBody: monoBody,
    labelSpacing: labelSpacing,
    overviewArt: overviewArt ?? this.overviewArt,
    textSize: textSize ?? this.textSize,
    attention: attention,
    attentionInk: attentionInk,
    fault: fault,
    select: select,
    alertShapes: alertShapes,
  );

  // Themes are switched discretely, not animated.
  @override
  RappTokens lerp(ThemeExtension<RappTokens>? other, double t) =>
      t < 0.5 || other is! RappTokens ? this : other;
}

/// Where theme images live (listed in pubspec.yaml).
const themeAssetDir = 'assets/themes';

const _font = 'Inter';
const _fontFallback = [
  'PingFang SC',
  'Hiragino Sans GB',
  'Noto Sans SC',
  'Microsoft YaHei',
];
/// The top bar's height. The corners' scrims start below it, so a click on the other corner's
/// button switches corners in one click instead of being eaten by the scrim.
const topBarHeight = 56.0;

const _mono = 'JetBrains Mono';
/// JetBrains Mono and Symbols Nerd Font Mono ship with the app (pubspec.yaml): the Nerd Font icons and the Powerline
/// signs the system fonts lack come from the latter, after the system monospace fonts.
const _monoFallback = ['SF Mono', 'Menlo', 'Cascadia Mono', 'Consolas', 'Symbols Nerd Font Mono', 'monospace'];

List<BoxShadow> _lampGlow(Color c, {double alpha = .6, double blur = 8}) => [
  BoxShadow(color: c.withValues(alpha: alpha), blurRadius: blur),
];

/// Text glow goes on every text style, so buttons and dropdowns get it too.
TextTheme _withShadows(TextTheme tt, List<Shadow> s) {
  if (s.isEmpty) return tt;
  TextStyle? g(TextStyle? x) => x?.copyWith(shadows: s);
  return tt.copyWith(
    displayLarge: g(tt.displayLarge),
    displayMedium: g(tt.displayMedium),
    displaySmall: g(tt.displaySmall),
    headlineLarge: g(tt.headlineLarge),
    headlineMedium: g(tt.headlineMedium),
    headlineSmall: g(tt.headlineSmall),
    titleLarge: g(tt.titleLarge),
    titleMedium: g(tt.titleMedium),
    titleSmall: g(tt.titleSmall),
    bodyLarge: g(tt.bodyLarge),
    bodyMedium: g(tt.bodyMedium),
    bodySmall: g(tt.bodySmall),
    labelLarge: g(tt.labelLarge),
    labelMedium: g(tt.labelMedium),
    labelSmall: g(tt.labelSmall),
  );
}

RappTokens tokensFor(RappTheme theme) {
  switch (theme) {
    case RappTheme.matrix:
      const on = Color(0xFFB6FFC8);
      return RappTokens(
        bg: const Color(0xFF020A04),
        panel: const [Color(0xFF041208)],
        raise: const [Color(0xFF07200F)],
        line: const Color(0xFF176A33),
        text: const Color(0xFF7DFF9E),
        muted: const Color(0xFF3FBF68),
        on: on,
        accent: const Color(0xFFF2FFF5),
        accentInk: const Color(0xFF02240C),
        tint: const Color.fromRGBO(125, 255, 158, .17),
        warn: const Color(0xFFFFB347),
        danger: const Color(0xFFFF5C5C),
        r: 0,
        glow: _lampGlow(on),
        textGlow: const [
          Shadow(color: Color.fromRGBO(125, 255, 158, .55), blurRadius: 6),
        ],
        font: _font,
        fontFallback: _fontFallback,
        mono: _mono,
        monoFallback: _monoFallback,
        monoBody: true,
        labelSpacing: 0.06,
        overviewArt: 'overview_matrix.png',
      );
    case RappTheme.avatar:
      const on = Color(0xFF6FE3FF);
      return RappTokens(
        bg: const Color(0xFF0C1418),
        panel: const [
          Color.fromRGBO(255, 255, 255, .035),
          Color.fromRGBO(255, 255, 255, .01),
        ],
        raise: const [
          Color.fromRGBO(150, 225, 255, .14),
          Color.fromRGBO(150, 225, 255, .07),
        ],
        // The glass panel is see-through, made for the dark backdrop; over a light remote
        // window it vanishes. Same look, but solid.
        float: const [Color(0xFF13222A), Color(0xFF0E181D)],
        line: const Color.fromRGBO(150, 225, 255, .45),
        text: const Color(0xFFE9FAFF),
        muted: const Color(0xFF93C9DD),
        on: on,
        accent: const Color(0xFFFF9A3D),
        accentInk: const Color(0xFF2A1400),
        tint: const Color.fromRGBO(255, 154, 61, .13),
        warn: const Color(0xFFFFB45C),
        danger: const Color(0xFFFF6B6B),
        r: 4,
        glow: _lampGlow(on),
        textGlow: const [],
        font: _font,
        fontFallback: _fontFallback,
        mono: _mono,
        monoFallback: _monoFallback,
        monoBody: false,
        labelSpacing: 0.06,
        overviewArt: 'overview_avatar.png',
      );
    case RappTheme.westworld:
      const on = Color(0xFFFFFFFF);
      return RappTokens(
        bg: const Color(0xFF070707),
        panel: const [Color(0xFF0E0E0E)],
        raise: const [Color(0xFF1A1A1A)],
        line: const Color(0xFF3A3A3A),
        text: const Color(0xFFF4F4F2),
        muted: const Color(0xFFA3A3A0),
        on: on,
        accent: const Color(0xFFFF3B30),
        accentInk: const Color(0xFF1A0000),
        tint: const Color.fromRGBO(255, 59, 48, .14),
        warn: const Color(0xFFFF9F0A),
        danger: const Color(0xFFFF453A),
        r: 2,
        glow: _lampGlow(on),
        textGlow: const [],
        font: _font,
        fontFallback: _fontFallback,
        mono: _mono,
        monoFallback: _monoFallback,
        monoBody: false,
        labelSpacing: 0.12,
        overviewArt: 'overview_westworld.png',
      );
    case RappTheme.bull:
      return RappTokens(
        bg: bullBg,
        panel: const [bullPanel],
        raise: const [bullPick],
        line: bullLine,
        text: bullText,
        muted: bullMuted,
        on: bullRed,
        accent: bullRed,
        accentInk: bullBg,
        tint: bullPick,
        warn: bullYellow,
        danger: bullWhite,
        attention: bullYellow,
        attentionInk: bullBlack,
        fault: bullWhite,
        select: bullRed,
        alertShapes: true,
        r: 2,
        // No glow, no blur, no scan lines: they tire the eyes over a long day.
        glow: const [],
        textGlow: const [],
        font: _font,
        fontFallback: _fontFallback,
        mono: _mono,
        monoFallback: _monoFallback,
        monoBody: false,
        labelSpacing: 0.06,
        // No picture in the overview (SF-261213-12: the overview loses its pictures, no new ones are added).
      );
  }
}

/// Bull's colours (SF-261213-11), after a stock screen's up-day red, toned to be looked at all day: a deep warm black
/// (pure black makes red words shimmer), pale rose words, the saturated red only on words, lines and small blocks.
/// A warning, an error and 需要你 are never red: yellow, white, and a solid yellow block. Tested in bull_theme_test.dart.
const bullBg = Color(0xFF140A0A);
const bullPanel = Color(0xFF1E0F0E);
const bullLine = Color(0xFF4A1F1C);
const bullPick = Color(0xFF3A1512);
const bullText = Color(0xFFF2C4BC);
const bullMuted = Color(0xFFC08A82);
const bullRed = Color(0xFFFF5A4E);
const bullYellow = Color(0xFFFFD54A);
const bullWhite = Color(0xFFFFFFFF);
const bullBlack = Color(0xFF000000);

/// The one line height of every text style.
const _lineHeight = 1.4;

/// Every text style at [size] and one line height: one text size throughout (the dashboard
/// numbers set their own), and a switch row's title (bodyLarge, 1.5) no taller than the text beside it.
TextTheme _oneSize(TextTheme tt, double size) {
  TextStyle? z(TextStyle? x) => x?.copyWith(fontSize: size, height: _lineHeight);
  return tt.copyWith(
    displayLarge: z(tt.displayLarge),
    displayMedium: z(tt.displayMedium),
    displaySmall: z(tt.displaySmall),
    headlineLarge: z(tt.headlineLarge),
    headlineMedium: z(tt.headlineMedium),
    headlineSmall: z(tt.headlineSmall),
    titleLarge: z(tt.titleLarge),
    titleMedium: z(tt.titleMedium),
    titleSmall: z(tt.titleSmall),
    bodyLarge: z(tt.bodyLarge),
    bodyMedium: z(tt.bodyMedium),
    bodySmall: z(tt.bodySmall),
    labelLarge: z(tt.labelLarge),
    labelMedium: z(tt.labelMedium),
    labelSmall: z(tt.labelSmall),
  );
}

/// Whether [p] is driven by touch (iOS, Android) rather than a pointer.
bool touchPlatform(TargetPlatform p) => p == TargetPlatform.iOS || p == TargetPlatform.android;

/// The height of every clickable control: the 48 touch target, or 40 with a pointer.
double controlHeightFor(TargetPlatform p) => touchPlatform(p) ? 48 : 40;

/// [controlHeightFor] the platform of [c]'s theme.
double controlHeightOf(BuildContext c) {
  final base = controlHeightFor(Theme.of(c).platform);
  final min = ControlMetrics.maybeOf(c)?.minHeight;
  return min != null && min > base ? min : base;
}

/// The gap between two controls stacked in a section (8 unless a [ControlMetrics] above says otherwise).
double controlGapOf(BuildContext c) => ControlMetrics.maybeOf(c)?.gap ?? 8;

/// A page that wants bigger touch targets (the phone shell: 56 high, 12 apart) says so here; the controls
/// below read it through [controlHeightOf] and [controlGapOf]. Without one, nothing changes.
class ControlMetrics extends InheritedWidget {
  const ControlMetrics({super.key, this.minHeight, this.gap, required super.child});
  final double? minHeight, gap;

  static ControlMetrics? maybeOf(BuildContext c) => c.dependOnInheritedWidgetOfExactType<ControlMetrics>();

  @override
  bool updateShouldNotify(ControlMetrics o) => o.minHeight != minHeight || o.gap != gap;
}

/// [textSize]: the system's text size ([systemTextSize]), used by every text style.
/// [platform]: sets the control height (see [controlHeightFor]); defaults to [defaultTargetPlatform].
ThemeData themeDataFor(RappTheme theme, {double textSize = fallbackTextSize, TargetPlatform? platform}) {
  final plat = platform ?? defaultTargetPlatform;
  final touch = touchPlatform(plat);
  final t = tokensFor(theme).copyWith(textSize: textSize);
  final family = t.monoBody ? t.mono : t.font;
  final fallback = t.monoBody ? t.monoFallback : t.fontFallback;
  final scheme = ColorScheme.dark(
    surface: t.bg,
    primary: t.text,
    onPrimary: t.bg,
    error: t.fault,
    onError: t.fault == t.accent ? t.accentInk : bullBlack,
    outline: t.line,
    onSurface: t.text,
    onSurfaceVariant: t.muted,
  );
  OutlineInputBorder outline(Color c) => OutlineInputBorder(
        borderRadius: BorderRadius.circular(t.r),
        borderSide: BorderSide(color: c),
      );
  final button = ButtonStyle(
    minimumSize: const WidgetStatePropertyAll(Size(48, 48)),
    shape: WidgetStatePropertyAll(
      RoundedRectangleBorder(borderRadius: BorderRadius.circular(t.r)),
    ),
  );
  return ThemeData(
    useMaterial3: true,
    brightness: Brightness.dark,
    platform: plat,
    visualDensity: touch ? VisualDensity.standard : VisualDensity.compact,
    materialTapTargetSize: touch ? MaterialTapTargetSize.padded : MaterialTapTargetSize.shrinkWrap,
    colorScheme: scheme,
    scaffoldBackgroundColor: t.bg,
    canvasColor: t.bg,
    fontFamily: family,
    fontFamilyFallback: fallback,
    textTheme: _withShadows(_oneSize(Typography.material2021().white
        .apply(
          fontFamily: family,
          fontFamilyFallback: fallback,
          bodyColor: t.text,
          displayColor: t.text,
        )
        .copyWith(
          bodyMedium: TextStyle(
            height: _lineHeight,
            color: t.text,
            fontFamily: family,
            fontFamilyFallback: fallback,
          ),
        ), textSize), t.textGlow),
    filledButtonTheme: FilledButtonThemeData(style: button),
    elevatedButtonTheme: ElevatedButtonThemeData(style: button),
    outlinedButtonTheme: OutlinedButtonThemeData(style: button),
    textButtonTheme: TextButtonThemeData(style: button),
    iconButtonTheme: IconButtonThemeData(style: button),
    // Switch and checkbox rows as tall as a dropdown or a button (48 touch, 40 with a pointer via the
    // density), not Material's 56 / 72.
    listTileTheme: const ListTileThemeData(minTileHeight: 48, minVerticalPadding: 4),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected) ? t.accentInk : t.muted),
      trackColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected) ? t.accent : t.line),
      trackOutlineColor: WidgetStatePropertyAll(t.line),
    ),
    checkboxTheme: CheckboxThemeData(
      fillColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? t.accent : Colors.transparent),
      checkColor: WidgetStatePropertyAll(t.accentInk),
      side: BorderSide(color: t.line),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(t.r / 2)),
    ),
    popupMenuTheme: PopupMenuThemeData(
      color: t.bg,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(t.r),
        side: BorderSide(color: t.text),
      ),
      elevation: 8,
      shadowColor: Colors.black,
    ),
    inputDecorationTheme: InputDecorationTheme(
      isDense: true,
      // A single line is at least as tall as a control (a multi-line field just grows); the
      // padding stays below that so the minimum decides, whatever the platform's text metrics.
      constraints: BoxConstraints(minHeight: controlHeightFor(plat)),
      contentPadding: EdgeInsets.symmetric(
        horizontal: 12,
        vertical: (controlHeightFor(plat) - textSize * _lineHeight) / 2,
      ),
      floatingLabelBehavior: FloatingLabelBehavior.always,
      border: outline(t.line),
      enabledBorder: outline(t.line),
      focusedBorder: outline(t.text),
      errorBorder: outline(scheme.error),
      focusedErrorBorder: outline(scheme.error),
      errorStyle: TextStyle(color: scheme.error),
    ),
    sliderTheme: SliderThemeData(
      activeTrackColor: t.accent,
      inactiveTrackColor: t.line,
      thumbColor: t.accent,
      overlayShape: SliderComponentShape.noOverlay,
      trackHeight: 3,
    ),
    extensions: [t],
  );
}

/// A dialog's inset: Material's default, with less above and below in a short window (a landscape phone,
/// the keyboard up) so the dialog keeps its room for the content.
EdgeInsets shortWindowDialogInset(BuildContext context) =>
    EdgeInsets.symmetric(horizontal: 40, vertical: MediaQuery.sizeOf(context).height < 600 ? 4 : 24);

/// A dialog's button row: Material's default (null), with less under the buttons in a short window. A 360 dp
/// tall phone with the keyboard up leaves the lock prompt under 70 dp, less than the default row needs.
EdgeInsets? shortWindowDialogActions(BuildContext context) =>
    MediaQuery.sizeOf(context).height < 600 ? const EdgeInsets.fromLTRB(24, 0, 24, 8) : null;
