import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../l10n/language.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import 'paper_focus.dart';
import 'system_font.dart';

/// The themes. The names here are only the code's and the prefs file's; people see [themeLabel], a thing
/// each one looks like, the same word in every language (the films' names are not ours to use). Default is [RappTheme.matrix].
/// [RappTheme.westworld] is shown as Carbon (it was Ink; the saved name stays, so who picked Ink has Carbon).
/// [RappTheme.paper] is Paper, for colour e-ink screens (SF-261213-10): see [RappTokens.eink].
/// [RappTheme.bull] is Bull (SF-261213-11): Terminal's layout in the red a Chinese stock screen shows on an up day.
enum RappTheme { avatar, matrix, westworld, paper, bull }

/// The theme a new install starts in, and the one the round table always shows in (rt-entry, 12-25).
const defaultTheme = RappTheme.matrix;

const themeOrder = [
  RappTheme.avatar,
  RappTheme.matrix,
  RappTheme.westworld,
  RappTheme.paper,
  RappTheme.bull,
];

String themeLabel(RappTheme t) => switch (t) {
  RappTheme.avatar => 'Hologram', // ice blue on see-through panels
  RappTheme.matrix => 'Terminal', // an old CRT terminal: glowing green on black
  RappTheme.westworld => 'Carbon', // black and white, easy on the eyes for long hours on OLED screens
  RappTheme.paper => 'Paper', // black on white with four strong colours, for colour e-ink screens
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
    this.textSize = fallbackTextSize,
    this.eink = false,
    Color? info,
    Color? ok,
    Color? attention,
    Color? attentionInk,
    Color? fault,
    Color? select,
    this.alertShapes = false,
  })  : float = float ?? panel,
        info = info ?? on,
        ok = ok ?? on,
        attention = attention ?? accent,
        attentionInk = attentionInk ?? accentInk,
        fault = fault ?? accent,
        select = select ?? text;

  /// Paper, for colour e-ink screens (SF-261213-10): white paper, black ink, four strong colours. Such a screen
  /// washes colours out, shows grey as dither and redraws slowly, so in this theme nothing is see-through, nothing
  /// has a shadow or a gradient, lines are at least [stroke] wide, a highlight is a solid block with white bold
  /// words, nothing moves for show (the app runs with reduced motion and bold text, see [paperMedia]) and a
  /// spinner is the word 加载中 ([BusyMark]).
  final bool eink;

  /// Links and information (Paper's blue); the other themes use [on].
  final Color info;

  /// Success and online (Paper's green); the other themes use [on].
  final Color ok;

  /// The width of a frame or a rule: 2 in Paper (an e-ink screen loses thinner ones), 1 elsewhere.
  double get stroke => eink ? 2 : 1;

  /// A frame in [color] (default [line]) [stroke] wide.
  Border frame([Color? color]) => Border.all(color: color ?? line, width: stroke);

  /// One side of [frame].
  BorderSide side([Color? color]) => BorderSide(color: color ?? line, width: stroke);

  /// [c] at [alpha]; in Paper, which draws nothing see-through, [c] itself.
  Color fade(Color c, double alpha) => eink ? c : c.withValues(alpha: alpha);

  /// [s], or none in Paper.
  List<BoxShadow> shadows(List<BoxShadow> s) => eink ? const [] : s;

  /// A selected or highlighted thing's fill and words: Paper's solid black block with white words; elsewhere
  /// [tint] under [text].
  Color get pickFill => eink ? text : tint;
  Color get pickInk => eink ? bg : text;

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
      border: frame(border),
    );
  }

  BoxDecoration panelBox({Color? border}) => _box(panel, border);
  BoxDecoration raiseBox({Color? border}) => _box(raise, border);
  BoxDecoration floatBox({Color? border}) => _box(float, border);

  @override
  RappTokens copyWith({Color? bg, Color? text, double? textSize, List<String>? fontFallback}) => RappTokens(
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
    fontFallback: fontFallback ?? this.fontFallback,
    mono: mono,
    monoFallback: monoFallback,
    monoBody: monoBody,
    labelSpacing: labelSpacing,
    textSize: textSize ?? this.textSize,
    eink: eink,
    info: info,
    ok: ok,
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

const _font = 'Inter';
const _fontFallback = [
  'PingFang SC',
  'Hiragino Sans GB',
  'Noto Sans SC',
  'Microsoft YaHei',
];

/// [base] for text in [language]. Japanese puts the Japanese fonts first (i18n spec §2.1): the Chinese ones above also
/// have kana and kanji, and Japanese words would come out in Chinese glyph shapes (言, 続 drawn the Chinese way).
/// Hiragino Sans is macOS's and iOS's, Noto Sans JP Linux's and Android's, Yu Gothic UI Windows'.
List<String> fontFallbackFor(AppLanguage language, List<String> base) => language == AppLanguage.ja
    ? ['Hiragino Sans', 'Noto Sans JP', 'Yu Gothic UI', ...base]
    : base;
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
      );
    case RappTheme.paper:
      return RappTokens(
        bg: paperWhite,
        panel: const [paperWhite],
        raise: const [paperWhite],
        line: paperBlack,
        text: paperBlack,
        muted: paperGrey,
        on: paperGreen,
        accent: paperRed,
        accentInk: paperWhite,
        // A highlight is a solid block ([RappTokens.pickFill]), never a pale ground: this tint paints nothing.
        tint: paperWhite,
        warn: paperOrange,
        danger: paperRed,
        info: paperBlue,
        ok: paperGreen,
        r: 2,
        glow: const [],
        textGlow: const [],
        font: _font,
        fontFallback: _fontFallback,
        mono: _mono,
        monoFallback: _monoFallback,
        monoBody: false,
        labelSpacing: 0.12,
        // No picture in the overview's corner (SF-261213-12): none is made for Paper.
        eink: true,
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
      );
  }
}

/// Paper's colours (SF-261213-10). Colour e-ink washes colours out and darkens them, so the four colours are full,
/// deep and pure, each at least 6:1 on the white paper (and white words at least 6:1 on them); the grey is a dark
/// one, since a pale grey turns to dither. Tested in tokens_test.dart.
const paperWhite = Color(0xFFFFFFFF);
const paperBlack = Color(0xFF000000);
const paperGrey = Color(0xFF333333);
const paperRed = Color(0xFFC8000A);
const paperBlue = Color(0xFF0039B3);
const paperGreen = Color(0xFF006B1A);
const paperOrange = Color(0xFFA04800);

/// Selected words in an input (SF-261213-15): a solid light grey, drawn under the words (Flutter paints a selection
/// before the text), so they stay black on grey (12.5:1), never on a see-through wash.
const paperSelection = Color(0xFFC8C8C8);

/// The colours Paper may draw words in: black, the grey, the four colours, and white (only on a solid block).
const paperWords = [paperBlack, paperGrey, paperRed, paperBlue, paperGreen, paperOrange, paperWhite];

/// Paper's colours other than black, grey and white: words in them are bold.
const paperColours = [paperRed, paperBlue, paperGreen, paperOrange];

/// What Paper asks of the screen: no motion for show, every word bold (colour words above all must be bold
/// on colour e-ink, and the body a step heavier than in the other themes). Other themes: [data] as it is.
MediaQueryData paperMedia(MediaQueryData data, RappTheme theme) =>
    theme == RappTheme.paper ? data.copyWith(disableAnimations: true, boldText: true) : data;

/// [child] under [paperMedia] for [theme]: put right under the MaterialApp (its builder). Paper also frames the
/// keyboard focus there ([PaperFocusRing]), over every page, dialog and menu.
Widget paperScope(BuildContext context, RappTheme theme, Widget child) => theme == RappTheme.paper
    ? MediaQuery(data: paperMedia(MediaQuery.of(context), theme), child: PaperFocusRing(child: child))
    : child;

/// A chip's motion: none under Paper (SF-261213-20), Material's otherwise. Chips have no theme for their fades
/// (picked, turned on, the check sliding in), so every chip passes this as its `chipAnimationStyle`.
ChipAnimationStyle? chipMotion(BuildContext context) => RappTokens.of(context).eink
    ? ChipAnimationStyle(
        enableAnimation: AnimationStyle.noAnimation,
        selectAnimation: AnimationStyle.noAnimation,
        avatarDrawerAnimation: AnimationStyle.noAnimation,
        deleteDrawerAnimation: AnimationStyle.noAnimation,
      )
    : null;

/// A page change with no motion (Paper): the new page is simply there.
class _NoTransition extends PageTransitionsBuilder {
  const _NoTransition();
  @override
  Widget buildTransitions<T>(PageRoute<T> route, BuildContext context, Animation<double> animation,
          Animation<double> secondaryAnimation, Widget child) =>
      child;
}

/// Something is loading: [spinner], or in Paper the still word 加载中, since a spinner on e-ink is a smear redrawn
/// many times a second.
class BusyMark extends StatelessWidget {
  const BusyMark({super.key, required this.spinner, this.style});
  final Widget spinner;
  final TextStyle? style;

  /// The word, in the app's language (the mark itself reads it from its context).
  static String get word => uiMNow.tokensLoading;

  @override
  Widget build(BuildContext context) {
    final t = Theme.of(context).extension<RappTokens>();
    if (t == null || !t.eink) return spinner;
    return Text(context.uiMWords.tokensLoading, key: const Key('busy-word'), maxLines: 1, softWrap: false, style: (style ?? const TextStyle()).copyWith(color: t.muted));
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

/// Every text style bold (Paper): the words a span or a painter draws from the theme's styles are bold too, not
/// only what Text makes bold under [MediaQueryData.boldText].
TextTheme _bold(TextTheme tt) {
  TextStyle? b(TextStyle? x) => x?.copyWith(fontWeight: FontWeight.w700);
  return tt.copyWith(
    displayLarge: b(tt.displayLarge),
    displayMedium: b(tt.displayMedium),
    displaySmall: b(tt.displaySmall),
    headlineLarge: b(tt.headlineLarge),
    headlineMedium: b(tt.headlineMedium),
    headlineSmall: b(tt.headlineSmall),
    titleLarge: b(tt.titleLarge),
    titleMedium: b(tt.titleMedium),
    titleSmall: b(tt.titleSmall),
    bodyLarge: b(tt.bodyLarge),
    bodyMedium: b(tt.bodyMedium),
    bodySmall: b(tt.bodySmall),
    labelLarge: b(tt.labelLarge),
    labelMedium: b(tt.labelMedium),
    labelSmall: b(tt.labelSmall),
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
/// [language]: picks the font fallback ([fontFallbackFor]); defaults to [currentLanguage]. The app passes the language
/// it shows, so the theme is built again when it changes.
ThemeData themeDataFor(RappTheme theme, {double textSize = fallbackTextSize, TargetPlatform? platform, AppLanguage? language}) {
  final plat = platform ?? defaultTargetPlatform;
  final touch = touchPlatform(plat);
  final base = tokensFor(theme);
  final t = base.copyWith(textSize: textSize, fontFallback: fontFallbackFor(language ?? currentLanguage, base.fontFallback));
  final family = t.monoBody ? t.mono : t.font;
  final fallback = t.monoBody ? t.monoFallback : t.fontFallback;
  final ink = t.eink;
  final scheme = ink
      // Every surface Material picks for a dialog, a menu or a sheet is the paper; nothing is tinted.
      ? ColorScheme.light(
          surface: t.bg,
          primary: t.text,
          onPrimary: t.bg,
          secondary: t.text,
          onSecondary: t.bg,
          tertiary: t.text,
          onTertiary: t.bg,
          primaryContainer: t.text,
          onPrimaryContainer: t.bg,
          secondaryContainer: t.text,
          onSecondaryContainer: t.bg,
          error: t.accent,
          onError: t.accentInk,
          outline: t.line,
          outlineVariant: t.line,
          onSurface: t.text,
          onSurfaceVariant: t.muted,
          surfaceTint: Colors.transparent,
          surfaceDim: t.bg,
          surfaceBright: t.bg,
          surfaceContainerLowest: t.bg,
          surfaceContainerLow: t.bg,
          surfaceContainer: t.bg,
          surfaceContainerHigh: t.bg,
          surfaceContainerHighest: t.bg,
          inverseSurface: t.text,
          onInverseSurface: t.bg,
          shadow: Colors.transparent,
          scrim: Colors.transparent,
        )
      : ColorScheme.dark(
          surface: t.bg,
          primary: t.text,
          onPrimary: t.bg,
          error: t.fault,
          onError: t.fault == t.accent ? t.accentInk : bullBlack,
          outline: t.line,
          onSurface: t.text,
          onSurfaceVariant: t.muted,
        );
  OutlineInputBorder outline(Color c, [double? width]) => OutlineInputBorder(
        borderRadius: BorderRadius.circular(t.r),
        borderSide: ink ? BorderSide(color: c, width: width ?? t.stroke) : BorderSide(color: c),
      );
  final button = ink
      ? ButtonStyle(
          minimumSize: const WidgetStatePropertyAll(Size(48, 48)),
          shape: WidgetStatePropertyAll(
            RoundedRectangleBorder(borderRadius: BorderRadius.circular(t.r)),
          ),
          elevation: const WidgetStatePropertyAll(0),
          shadowColor: const WidgetStatePropertyAll(Colors.transparent),
          overlayColor: const WidgetStatePropertyAll(Colors.transparent),
          splashFactory: NoSplash.splashFactory,
          // No fade between states (SF-261213-20): Material fades a button's words (and its fill, elevation)
          // over 200 ms when it turns on, is pressed or picked, so the first frame of a button that has just
          // turned on is a black block with dark grey words, and e-ink may stop on that frame. A widget's own
          // style leaves this unset, so the theme's zero reaches every RappButton and Material button.
          animationDuration: Duration.zero,
          // Material's disabled words and fills are see-through: the dark grey and the paper instead.
          foregroundColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.disabled) ? t.muted : null),
          iconColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.disabled) ? t.muted : null),
          backgroundColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.disabled) ? t.bg : null),
        )
      : ButtonStyle(
          minimumSize: const WidgetStatePropertyAll(Size(48, 48)),
          shape: WidgetStatePropertyAll(
            RoundedRectangleBorder(borderRadius: BorderRadius.circular(t.r)),
          ),
        );
  final noShadow = ink ? Colors.transparent : null;
  final framed = RoundedRectangleBorder(borderRadius: BorderRadius.circular(t.r), side: t.side(t.text));
  return ThemeData(
    useMaterial3: true,
    brightness: ink ? Brightness.light : Brightness.dark,
    platform: plat,
    visualDensity: touch ? VisualDensity.standard : VisualDensity.compact,
    materialTapTargetSize: touch ? MaterialTapTargetSize.padded : MaterialTapTargetSize.shrinkWrap,
    colorScheme: scheme,
    scaffoldBackgroundColor: t.bg,
    canvasColor: t.bg,
    fontFamily: family,
    fontFamilyFallback: fallback,
    textTheme: _withShadows((ink ? _bold : (TextTheme x) => x)(_oneSize((ink ? Typography.material2021().black : Typography.material2021().white)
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
        ), textSize)), t.textGlow),
    filledButtonTheme: FilledButtonThemeData(style: button),
    elevatedButtonTheme: ElevatedButtonThemeData(style: button),
    outlinedButtonTheme: OutlinedButtonThemeData(
        style: ink ? button.copyWith(side: WidgetStatePropertyAll(t.side(t.text))) : button),
    textButtonTheme: TextButtonThemeData(style: button),
    iconButtonTheme: IconButtonThemeData(style: button),
    // Paper: menu rows and segments switch colour at once too (the rest of [button] is for push buttons).
    menuButtonTheme: ink ? const MenuButtonThemeData(style: ButtonStyle(animationDuration: Duration.zero)) : null,
    segmentedButtonTheme:
        ink ? const SegmentedButtonThemeData(style: ButtonStyle(animationDuration: Duration.zero)) : null,
    // Switch and checkbox rows as tall as a dropdown or a button (48 touch, 40 with a pointer via the
    // density), not Material's 56 / 72.
    listTileTheme: const ListTileThemeData(minTileHeight: 48, minVerticalPadding: 4),
    switchTheme: SwitchThemeData(
      // Paper: off is a white thumb in a black frame on white; on is a white thumb on a solid black track.
      thumbColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected)
          ? t.accentInk
          : (ink ? t.text : t.muted)),
      trackColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected)
          ? (ink ? t.text : t.accent)
          : (ink ? t.bg : t.line)),
      trackOutlineColor: WidgetStatePropertyAll(ink ? t.text : t.line),
      trackOutlineWidth: ink ? WidgetStatePropertyAll(t.stroke) : null,
      overlayColor: ink ? const WidgetStatePropertyAll(Colors.transparent) : null,
    ),
    checkboxTheme: CheckboxThemeData(
      fillColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? (ink ? t.text : t.accent) : Colors.transparent),
      checkColor: WidgetStatePropertyAll(ink ? t.bg : t.accentInk),
      side: ink ? t.side(t.text) : BorderSide(color: t.line),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(t.r / 2)),
      overlayColor: ink ? const WidgetStatePropertyAll(Colors.transparent) : null,
    ),
    radioTheme: ink
        ? RadioThemeData(
            fillColor: WidgetStatePropertyAll(t.text),
            overlayColor: const WidgetStatePropertyAll(Colors.transparent),
          )
        : null,
    popupMenuTheme: PopupMenuThemeData(
      color: t.bg,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(t.r),
        side: ink ? t.side(t.text) : BorderSide(color: t.text),
      ),
      elevation: ink ? 0 : 8,
      shadowColor: ink ? Colors.transparent : Colors.black,
      surfaceTintColor: noShadow,
    ),
    // Paper: Material's own see-through washes (hover, press, splash) and shadows are off; dialogs and sheets
    // stand on a 2 px black frame instead of a shadow and a dimmed page; rules are 2 px black.
    splashFactory: ink ? NoSplash.splashFactory : null,
    hoverColor: noShadow,
    highlightColor: noShadow,
    splashColor: noShadow,
    focusColor: noShadow,
    shadowColor: noShadow,
    disabledColor: ink ? t.muted : null,
    dividerColor: ink ? t.line : null,
    dividerTheme: ink ? DividerThemeData(color: t.line, thickness: t.stroke, space: 8) : null,
    pageTransitionsTheme: ink
        ? const PageTransitionsTheme(builders: {
            TargetPlatform.android: _NoTransition(),
            TargetPlatform.iOS: _NoTransition(),
            TargetPlatform.macOS: _NoTransition(),
            TargetPlatform.windows: _NoTransition(),
            TargetPlatform.linux: _NoTransition(),
            TargetPlatform.fuchsia: _NoTransition(),
          })
        : null,
    dialogTheme: ink
        ? DialogThemeData(
            backgroundColor: t.bg,
            surfaceTintColor: Colors.transparent,
            shadowColor: Colors.transparent,
            elevation: 0,
            shape: framed,
            barrierColor: Colors.transparent,
          )
        : null,
    bottomSheetTheme: ink
        ? BottomSheetThemeData(
            backgroundColor: t.bg,
            surfaceTintColor: Colors.transparent,
            shadowColor: Colors.transparent,
            elevation: 0,
            modalElevation: 0,
            modalBackgroundColor: t.bg,
            modalBarrierColor: Colors.transparent,
            shape: framed,
          )
        : null,
    menuTheme: ink
        ? MenuThemeData(
            style: MenuStyle(
              backgroundColor: WidgetStatePropertyAll(t.bg),
              surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
              shadowColor: const WidgetStatePropertyAll(Colors.transparent),
              elevation: const WidgetStatePropertyAll(0),
              side: WidgetStatePropertyAll(t.side(t.text)),
            ),
          )
        : null,
    cardTheme: ink
        ? CardThemeData(color: t.bg, surfaceTintColor: Colors.transparent, shadowColor: Colors.transparent, elevation: 0, shape: framed)
        : null,
    appBarTheme: ink
        ? AppBarTheme(
            backgroundColor: t.bg,
            foregroundColor: t.text,
            surfaceTintColor: Colors.transparent,
            shadowColor: Colors.transparent,
            elevation: 0,
            scrolledUnderElevation: 0,
          )
        : null,
    tooltipTheme: ink
        ? TooltipThemeData(
            decoration: BoxDecoration(color: t.text, borderRadius: BorderRadius.circular(t.r)),
            textStyle: TextStyle(color: t.bg, fontWeight: FontWeight.w700),
            waitDuration: const Duration(milliseconds: 500),
            exitDuration: Duration.zero,
          )
        : null,
    snackBarTheme: ink
        ? SnackBarThemeData(
            backgroundColor: t.text,
            contentTextStyle: TextStyle(color: t.bg, fontWeight: FontWeight.w700),
            actionTextColor: t.bg,
            elevation: 0,
          )
        : null,
    progressIndicatorTheme: ink
        ? ProgressIndicatorThemeData(color: t.text, linearTrackColor: t.bg, circularTrackColor: t.bg)
        : null,
    scrollbarTheme: ink
        ? ScrollbarThemeData(
            thumbColor: WidgetStatePropertyAll(t.text),
            trackColor: const WidgetStatePropertyAll(Colors.transparent),
            trackBorderColor: const WidgetStatePropertyAll(Colors.transparent),
          )
        : null,
    textSelectionTheme: ink
        ? TextSelectionThemeData(cursorColor: t.text, selectionColor: paperSelection, selectionHandleColor: t.text)
        : null,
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
      focusedBorder: outline(t.text, ink ? 3 : null),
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
