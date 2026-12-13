// A card at work (§10.1, U19, R4): drawn as the overview's session card, in the card's own place and size. Three lines: the
// record's title small, then the lamp, the status word, the session's name and where it runs, then what it said last.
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
  const where = [str(live.app), str(live.device)].filter(Boolean).join(' · ')
  e.setAttribute('aria-label', ['进入终端：' + name, word, where, msg].filter(Boolean).join('，'))
  if (ext.style?.personal) {
    e.classList.add('personal')
    e.append(make(document, 'div', 'ear'), make(document, 'div', 'pc', '个人'))
  }
  e.append(make(document, 'div', 'lt', title))

  // The lamp and the status word first, never cut (§10.1); then the name, then >_ with the program and the device, those
  // there are; the name and the last part are what a narrow card cuts.
  const t = make(document, 'div', 't')
  t.append(make(document, 'span', `lamp ${lampOf(live.state)}`), make(document, 'span', blocked ? 'w att' : 'w', word), make(document, 'span', 'nm', name))
  if (where) t.append(make(document, 'span', 's', '>_ ' + where))
  t.append(make(document, 'span', 'go', '›'))
  e.append(t)

  if (msg) e.append(make(document, 'div', 'm', msg))
  if (live.state === 'working') e.append(make(document, 'div', 'flow'))
  return e
}
