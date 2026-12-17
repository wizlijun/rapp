// The app's colours (RappTokens), which the built-in pages take for their own: the reader's 7, the canvas's 6 more, and
// the canvas's look (U22): light or dark, fonts, corners, line width, glow, flat for e-ink.
import type { PeleRenderOptions } from './pele-renderer'

/** The app's colours (RappTokens), which the page takes for its own. */
export interface Theme {
  bg: string
  text: string
  muted: string
  line: string
  raise: string
  link: string
  warn: string
}

/** The canvas's colours: the reader's, and 6 more that fall back on them (plan B's contract). */
export interface CanvasTheme extends Theme {
  on?: string
  panel?: string
  ok?: string
  attention?: string
  danger?: string
  /** With its alpha: rgba(r,g,b,a). */
  tint?: string
  // ---- The look (U22): every one optional, a map without them looks as the page did before. ----
  /** 'solid': the boxes (containers, cards, notes) are filled, as in the system's 浅色 and 深色 looks. Otherwise (the rApp
   *  look: 'glass', the default) they are a thin see-through wash of the theme's colour. */
  boxes?: string
  /** 'light' or 'dark' (the default): the page's color-scheme, and how text diagrams are drawn. */
  scheme?: string
  /** The body's font-family list; the system's by default. Terminal gives its monospace one. */
  font?: string
  /** The monospace font-family list (numbers, ticks, chips). */
  mono?: string
  /** Corner radius in px ('0' by default). */
  radius?: string
  /** Width of a frame or a rule in px ('1' by default; Paper '2'). */
  stroke?: string
  /** 'true': e-ink (Paper): nothing see-through, no shadow, no glow, nothing moves. */
  flat?: string
  /** The halo round a working lamp (a colour); 'none' for none. Default: [on]. */
  glow?: string
  /** A text-shadow on every word (Terminal's glow); none by default. */
  textGlow?: string
  /** A box-shadow under cards and other things that lie on the canvas; none by default. */
  shadow?: string
  /** A card's fill as a CSS background (a colour or a gradient, see-through in Hologram). Default: [panel]. */
  panelFill?: string
  /** The fill of a working or picked card, as a CSS background. Default: [raise]. */
  raiseFill?: string
  /** Links and information. Default: [link]. */
  info?: string
  /** Something went wrong (an error lamp, a frame that could not be read). Default: [danger]. */
  fault?: string
  /** The frame round the card the app picked (its report is open). Default: [text]. */
  select?: string
  /** Words on an [attention] or [warn] block. Default: [bg]. */
  attentionInk?: string
  /** Containers' names and headings. Default: [on]. */
  heading?: string
  /** [attention] as words (等确认): a deeper one where the fill colour is too pale to read on the page. Default: [attention]. */
  attentionText?: string
  /** [warn] as words (a lane over its limit, a diagram that could not be drawn). Default: [warn]. */
  warnText?: string
}

/** Until the app says otherwise: the app's themes are all dark. */
export const DEFAULT_THEME: Theme = {
  bg: '#121212', text: '#f4f4f2', muted: '#a3a3a0', line: '#3a3a3a', raise: '#1e1e1e', link: '#6fb8ff', warn: '#ff9f0a',
}

/** Diagrams in the app's colours. */
export function appearance(t: Theme & { scheme?: string }): NonNullable<PeleRenderOptions['appearance']> {
  return {
    theme: t.scheme === 'light' ? 'default' : 'dark',
    themeVariables: {
      background: t.bg, primaryColor: t.link, primaryTextColor: t.text, primaryBorderColor: t.muted,
      lineColor: t.text, secondaryColor: t.raise, tertiaryColor: t.line,
    },
  }
}

const COLOURS: (keyof Theme)[] = ['bg', 'text', 'muted', 'line', 'raise', 'link', 'warn']

/** The reader's 7 colours as CSS variables (--bg and so on). */
export function applyTheme(style: CSSStyleDeclaration, t: Theme): void {
  for (const name of COLOURS) style.setProperty(`--${name}`, t[name])
}

const SYSTEM_FONT = 'system-ui, -apple-system, "PingFang SC", "Noto Sans CJK SC", "Microsoft YaHei", sans-serif'
const SYSTEM_MONO = 'ui-monospace, "SF Mono", Menlo, Consolas, monospace'

/** A length in px from a number written as text; [fallback] when it is not one, or is below [least]. */
function px(v: string | undefined, fallback: number, least = 0): string {
  const n = v === undefined || v.trim() === '' ? NaN : Number(v)
  return `${Number.isFinite(n) && n >= least ? n : fallback}px`
}

/** The 7, the canvas's 6 and its look: each one not given is what it stands nearest to (plan B's contract). */
export function applyCanvasTheme(style: CSSStyleDeclaration, t: CanvasTheme): void {
  applyTheme(style, t)
  const flat = t.flat === 'true'
  const on = t.on ?? t.text
  const panel = t.panel ?? t.raise
  const raise = t.raise
  const more: Record<string, string> = {
    on,
    panel,
    ok: t.ok ?? t.link,
    attention: t.attention ?? t.text,
    danger: t.danger ?? t.warn,
    tint: t.tint ?? t.raise,
    // The look (U22).
    scheme: t.scheme === 'light' ? 'light' : 'dark',
    font: t.font || SYSTEM_FONT,
    mono: t.mono || SYSTEM_MONO,
    r: px(t.radius, 0),
    stroke: px(t.stroke, 1, 0.5),
    'panel-fill': flat ? panel : t.panelFill || panel,
    'raise-fill': flat ? raise : t.raiseFill || raise,
    info: t.info ?? t.link,
    fault: t.fault ?? t.danger ?? t.warn,
    select: t.select ?? t.text,
    'attention-ink': t.attentionInk ?? t.bg,
    heading: t.heading ?? on,
    'attention-text': t.attentionText ?? t.attention ?? t.text,
    'warn-text': t.warnText ?? t.warn,
    glow: flat || t.glow === 'none' ? 'transparent' : t.glow || on,
    'text-glow': flat || !t.textGlow ? 'none' : t.textGlow,
    shadow: flat || !t.shadow ? 'none' : t.shadow,
    // Flat: the frames hide what is under them, rules are solid, nothing moves.
    lift: flat ? 'transparent' : t.scheme === 'light' ? 'rgba(0, 0, 0, .22)' : 'rgba(0, 0, 0, .85)',
    veil: flat ? '1' : '.82',
    faint: flat ? '1' : '.6',
    ghost: flat ? '0' : '.05',
    motion: flat ? 'paused' : 'running',
  }
  for (const [name, value] of Object.entries(more)) style.setProperty(`--${name}`, value)
}
