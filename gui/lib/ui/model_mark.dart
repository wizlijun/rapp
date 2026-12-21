// The model mark at the right end of a card's first line (model-tier spec §4): [贵] [the maker's icon] [model·depth].
// Quiet on purpose: only the theme's own text, muted and line colours, the four tiers told apart by how full the box
// is; the one touch of colour is the theme's attention colour on a model not read.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../model_tier.dart';
import 'svg_path.dart';
import 'tokens.dart';
import 'vendor_mark_paths.dart';

/// The box's height, its words' size, and the room on its left and right inside it.
const modelMarkBoxHeight = 17.0;
const modelMarkFontSize = 12.0;
const modelMarkPad = 4.0;

/// The maker's icon, and its room to the box; 贵's size and its room to the icon.
const vendorMarkSize = 13.0;
const vendorMarkGap = 4.0;
const priceyFontSize = 11.0;
const priceyGap = 5.0;

/// The room a card leaves between its title and the mark, at least.
const modelMarkTitleGap = 8.0;

/// The mark of what runs in a terminal; null when no AI CLI is in front ([ai] null). [policy]: the tiers the device's
/// Host confirmed, else the table's own.
ModelMarkInfo? modelMarkOf(AiRun? ai, {ModelPolicy? policy}) =>
    ai == null ? null : markOf(ai, ModelTable.current, policy: policy);

/// How a mark's box is drawn: [fill] (null: none), the 1 px frame in [border] ([dashed] for 轻), the words in [text].
@immutable
class ModelBoxLook {
  const ModelBoxLook({this.fill, required this.border, this.dashed = false, required this.text});
  final Color? fill;
  final Color border, text;
  final bool dashed;

  @override
  bool operator ==(Object other) =>
      other is ModelBoxLook && other.fill == fill && other.border == border && other.dashed == dashed && other.text == text;

  @override
  int get hashCode => Object.hash(fill, border, dashed, text);

  @override
  String toString() => 'ModelBoxLook(fill: $fill, border: $border, dashed: $dashed, text: $text)';
}

/// The look of [info]'s box in [t]: 顶级 the fullest, then 强, 中 a plain frame, 轻 a dashed one; ? (not read, or not in
/// the table) a faint frame in the attention colour.
/// [onBlock]: the mark sits on Paper's solid black block (a picked card): drawn in white, 顶级 a white block with black
/// words, so it keeps its shape there.
ModelBoxLook modelBoxLook(ModelMarkInfo info, RappTokens t, {bool onBlock = false}) {
  final tier = info.tier;
  if (t.eink && onBlock) {
    final w = t.pickInk, b = t.pickFill;
    if (info.unknown || tier == null) return ModelBoxLook(border: w, text: w);
    return switch (tier) {
      Tier.top => ModelBoxLook(fill: w, border: w, text: b),
      Tier.strong => ModelBoxLook(border: w, text: w),
      Tier.mid => ModelBoxLook(border: w, dashed: true, text: w),
      Tier.light => ModelBoxLook(border: Colors.transparent, text: w),
    };
  }
  if (info.unknown || tier == null) {
    return ModelBoxLook(border: t.fade(t.warn, .45), text: t.fade(t.warn, .85));
  }
  // Paper has no faint fills: 顶级 a solid black block with white words, 强 a solid frame, 中 a dashed one, 轻 no
  // frame at all (the fullest to the emptiest, as elsewhere); ? the orange frame above.
  if (t.eink) {
    return switch (tier) {
      Tier.top => ModelBoxLook(fill: t.text, border: t.text, text: t.bg),
      Tier.strong => ModelBoxLook(border: t.text, text: t.text),
      Tier.mid => ModelBoxLook(border: t.text, dashed: true, text: t.text),
      Tier.light => ModelBoxLook(border: Colors.transparent, text: t.muted),
    };
  }
  return switch (tier) {
    Tier.top => ModelBoxLook(fill: t.muted.withValues(alpha: .42), border: t.muted, text: t.text),
    Tier.strong => ModelBoxLook(fill: t.muted.withValues(alpha: .22), border: t.muted.withValues(alpha: .7), text: t.muted),
    Tier.mid => ModelBoxLook(border: t.line, text: t.muted),
    Tier.light => ModelBoxLook(border: t.line, dashed: true, text: t.muted.withValues(alpha: .7)),
  };
}

/// How tall the mark is where it is shown: the box, or more where the text is made bigger.
double modelMarkHeight(BuildContext context) =>
    math.max(modelMarkBoxHeight, MediaQuery.textScalerOf(context).scale(modelMarkFontSize) + 5);

/// How tall a line of text in [style] is here: what a mark beside a title that may wrap is centred on.
double firstLineHeight(BuildContext context, TextStyle? style) {
  final s = DefaultTextStyle.of(context).style.merge(style);
  return MediaQuery.textScalerOf(context).scale(s.fontSize ?? 14) * (s.height ?? 1.4);
}

/// How wide a [Text] of [text] in [style] is here, on one line.
double lineWidth(BuildContext context, String text, TextStyle style) {
  final bold = MediaQuery.boldTextOf(context) ? const TextStyle(fontWeight: FontWeight.bold) : null;
  final p = TextPainter(
    text: TextSpan(text: text, style: DefaultTextStyle.of(context).style.merge(style).merge(bold)),
    textDirection: Directionality.of(context),
    textScaler: MediaQuery.textScalerOf(context),
    locale: Localizations.maybeLocaleOf(context),
    maxLines: 1,
  )..layout();
  final w = p.width;
  p.dispose();
  return w;
}

/// How wide [ModelMark] of [info] is drawn here.
double modelMarkWidth(BuildContext context, ModelMarkInfo info) =>
    (info.pricey ? lineWidth(context, context.uiMWords.modelMarkPricey, _priceyStyle(context)) + priceyGap : 0) +
    (info.vendor != null ? vendorMarkSize + vendorMarkGap : 0) +
    lineWidth(context, info.text, _boxStyle(context)) +
    2 * modelMarkPad;

/// The theme's own text style: Terminal's glow comes with it.
TextStyle _markBase(BuildContext context) => Theme.of(context).textTheme.bodySmall ?? DefaultTextStyle.of(context).style;

TextStyle _boxStyle(BuildContext context) =>
    _markBase(context).copyWith(fontSize: modelMarkFontSize, fontWeight: FontWeight.w500, height: 1, letterSpacing: 0);

TextStyle _priceyStyle(BuildContext context) {
  final t = RappTokens.of(context);
  return _markBase(context).copyWith(
    fontSize: priceyFontSize,
    fontWeight: FontWeight.bold,
    height: 1,
    fontFamily: t.font,
    fontFamilyFallback: t.fontFallback,
  );
}

/// [info] drawn: 贵 where it is pricey, the maker's icon where it is known, the box. Says nothing to a screen reader:
/// the card says [ModelMarkInfo.spoken] in its own label.
class ModelMark extends StatelessWidget {
  const ModelMark(this.info, {super.key = const Key('model-mark'), this.onBlock = false});
  final ModelMarkInfo info;

  /// On Paper's solid black block (a picked card): see [modelBoxLook].
  final bool onBlock;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final look = modelBoxLook(info, t, onBlock: onBlock);
    final white = t.eink && onBlock;
    final box = _modelBox(t, look, info.text, _boxStyle(context).copyWith(color: look.text));
    final vendor = info.vendor;
    return ExcludeSemantics(
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (info.pricey) ...[
            Text(
              context.uiMWords.modelMarkPricey,
              key: const Key('model-mark-pricey'),
              style: _priceyStyle(context).copyWith(color: white ? t.pickInk : t.muted),
            ),
            const SizedBox(width: priceyGap),
          ],
          if (vendor != null) ...[VendorMark(vendor, color: white ? t.pickInk : null), const SizedBox(width: vendorMarkGap)],
          SizedBox(key: const Key('model-mark-box'), height: modelMarkHeight(context), child: box),
        ],
      ),
    );
  }
}

/// The box itself: [text] in [words], drawn as [look] says.
Widget _modelBox(RappTokens t, ModelBoxLook look, String text, TextStyle words) {
  final radius = BorderRadius.circular(math.min(t.r, 3));
  final box = DecoratedBox(
    decoration: BoxDecoration(
      color: look.fill,
      border: look.dashed ? null : t.frame(look.border),
      borderRadius: radius,
    ),
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: modelMarkPad),
      child: Center(widthFactor: 1, child: Text(text, maxLines: 1, softWrap: false, style: words)),
    ),
  );
  return look.dashed ? CustomPaint(foregroundPainter: ModelDashedFrame(look.border, radius.topLeft.x, width: t.stroke), child: box) : box;
}

/// A tier on its own, its word (顶级, 强, 中, 轻) in the box a card's mark has at that tier: how the Host settings'
/// 模型 tab shows a row's tier.
class ModelTierBox extends StatelessWidget {
  const ModelTierBox(this.tier, {super.key});
  final Tier tier;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final look = modelBoxLook(ModelMarkInfo(text: tierWord(tier), tier: tier, spoken: tierWord(tier)), t);
    return SizedBox(
        height: modelMarkHeight(context), child: _modelBox(t, look, tierWord(tier), _boxStyle(context).copyWith(color: look.text)));
  }
}

/// 轻's frame: 1 px ([width]; 2 in Paper), dashed. The same dashes as a card that is not open ([DashedOutline]), shorter for the small box.
class ModelDashedFrame extends CustomPainter {
  ModelDashedFrame(this.color, this.radius, {this.width = 1});
  final Color color;
  final double radius, width;

  @override
  void paint(Canvas canvas, Size size) {
    final path = Path()..addRRect(RRect.fromRectAndRadius((Offset.zero & size).deflate(width / 2), Radius.circular(radius)));
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = width;
    for (final m in path.computeMetrics()) {
      for (var d = 0.0; d < m.length; d += 5) {
        canvas.drawPath(m.extractPath(d, math.min(d + 3, m.length)), p);
      }
    }
  }

  @override
  bool shouldRepaint(ModelDashedFrame o) => o.color != color || o.radius != radius || o.width != width;
}

/// The maker's icon, one colour (muted), [size] square.
class VendorMark extends StatelessWidget {
  const VendorMark(this.vendor, {super.key, this.size = vendorMarkSize, this.color});
  final Vendor vendor;
  final double size;

  /// Muted when null.
  final Color? color;

  @override
  Widget build(BuildContext context) => CustomPaint(
        key: Key('vendor-mark-${vendor.name}'),
        size: Size.square(size),
        painter: VendorMarkPainter(vendor, color ?? RappTokens.of(context).muted),
      );
}

/// How much bigger than its box a maker's icon is drawn: Gemini's thin star by 10%, so it weighs as the others do.
double vendorMarkScale(Vendor v) => v == Vendor.google ? 1.1 : 1.0;

/// Draws [vendor]'s 24-unit mark scaled to the box, centred.
class VendorMarkPainter extends CustomPainter {
  VendorMarkPainter(this.vendor, this.color);
  final Vendor vendor;
  final Color color;

  @override
  void paint(Canvas canvas, Size box) {
    final u = box.shortestSide / 24 * vendorMarkScale(vendor);
    canvas.save();
    canvas.translate((box.width - 24 * u) / 2, (box.height - 24 * u) / 2);
    canvas.scale(u);
    canvas.drawPath(vendorPath(vendor), Paint()..color = color);
    canvas.restore();
  }

  @override
  bool shouldRepaint(VendorMarkPainter old) => old.vendor != vendor || old.color != color;
}

/// [v]'s mark as a path on the 24-unit grid; built once.
Path vendorPath(Vendor v) => _paths[v]!;

final Map<Vendor, Path> _paths = {
  Vendor.anthropic: parseSvgPath(anthropicSvg),
  // fill-rule="evenodd" in the source: the knot's inner hexagon is a hole.
  Vendor.openai: parseSvgPath(openaiSvg)..fillType = PathFillType.evenOdd,
  Vendor.google: parseSvgPath(geminiSvg),
  Vendor.deepseek: parseSvgPath(deepseekSvg),
};
