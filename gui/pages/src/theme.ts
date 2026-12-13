// The app's colours (RappTokens), which the built-in pages take for their own: the reader's 7, and the canvas's 6 more.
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
}

/** Until the app says otherwise: the app's themes are all dark. */
export const DEFAULT_THEME: Theme = {
  bg: '#121212', text: '#f4f4f2', muted: '#a3a3a0', line: '#3a3a3a', raise: '#1e1e1e', link: '#6fb8ff', warn: '#ff9f0a',
}

/** Diagrams in the app's colours. */
export function appearance(t: Theme): NonNullable<PeleRenderOptions['appearance']> {
  return {
    theme: 'dark',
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

/** The 7, and the canvas's 6: each one not given is the reader's colour it stands nearest to. */
export function applyCanvasTheme(style: CSSStyleDeclaration, t: CanvasTheme): void {
  applyTheme(style, t)
  const more: Record<string, string> = {
    on: t.on ?? t.text,
    panel: t.panel ?? t.raise,
    ok: t.ok ?? t.link,
    attention: t.attention ?? t.text,
    danger: t.danger ?? t.warn,
    tint: t.tint ?? t.raise,
  }
  for (const [name, value] of Object.entries(more)) style.setProperty(`--${name}`, value)
}
