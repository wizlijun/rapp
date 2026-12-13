// A card at work (§10.1, U19, R4): drawn as the overview's session card, in the card's own place and size. Three lines: the
// record's title small, then the lamp, the session's name and its status line, then what it said last.
import { make, type DrawCtx } from './draw'
import type { CanvasNode } from './types'
import { openUrl } from './urls'
import { lampOf, liveWord } from './words'

const str = (v: unknown): string => (typeof v === 'string' ? v : '')

/** The session card for a card with rapp.live: a link the shell opens into the terminal. What the session says is text. */
export function drawLive(card: CanvasNode, ctx: DrawCtx): HTMLAnchorElement {
  const { document } = ctx
  const ext = card.rapp!
  const live = ext.live!
  const title = str(ext.data?.title)
  const name = str(live.name) || title
  const word = liveWord(live)
  const msg = str(live.msg).trim()
  const blocked = live.state === 'blocked'

  const e = make(document, 'a', 'node card live') as HTMLAnchorElement
  e.href = openUrl(card.id)
  if (blocked) e.classList.add('blocked')
  // The whole of the last message, which the card may cut (R4).
  if (msg) e.title = msg
  e.setAttribute('aria-label', `进入终端：${name}，${word}${msg ? `，${msg}` : ''}`)
  if (ext.style?.personal) {
    e.classList.add('personal')
    e.append(make(document, 'div', 'ear'), make(document, 'div', 'pc', '个人'))
  }
  e.append(make(document, 'div', 'lt', title))

  const t = make(document, 'div', 't')
  // The overview's second line: >_ then the program, the status word and the device, those there are.
  const s = make(document, 'span', 's', '>_ ')
  const parts: (string | HTMLElement)[] = []
  const app = str(live.app)
  const device = str(live.device)
  if (app) parts.push(app)
  parts.push(blocked ? make(document, 'span', 'att', word) : word)
  if (device) parts.push(device)
  parts.forEach((p, i) => {
    if (i) s.append(' · ')
    s.append(p)
  })
  t.append(make(document, 'span', `lamp ${lampOf(live.state)}`), make(document, 'span', 'nm', name), s, make(document, 'span', 'go', '›'))
  e.append(t)

  if (msg) e.append(make(document, 'div', 'm', msg))
  if (live.state === 'working') e.append(make(document, 'div', 'flow'))
  return e
}
