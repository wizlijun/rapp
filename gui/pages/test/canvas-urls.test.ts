import { describe, expect, it } from 'vitest'
import { openUrl, placeUrl } from '../src/canvas/urls'

describe('the two navigations', () => {
  it('open and place urls survive every reserved character', () => {
    const id = 'c2/k/item:RAPP 1/中文?&#+%'
    expect(openUrl(id)).toBe('rapp-do:open?node=c2%2Fk%2Fitem%3ARAPP%201%2F%E4%B8%AD%E6%96%87%3F%26%23%2B%25')
    expect(new URL(openUrl(id)).searchParams.get('node')).toBe(id)
    const p = new URL(placeUrl(id, { x: -40, y: 360.4, width: 1000, height: 330 })).searchParams
    expect([...p.keys()]).toEqual(['node', 'x', 'y', 'width', 'height'])
    expect([...p.values()]).toEqual([id, '-40', '360', '1000', '330'])
  })
  it('place never writes a number that is not finite', () => {
    expect(placeUrl('c1', { x: NaN, y: Infinity, width: -Infinity, height: 120.4 })).toBe('rapp-do:place?node=c1&x=0&y=0&width=0&height=120')
  })
  it('place of a frame named with a slash and 中文', () => {
    expect(placeUrl('c/画布 1', { x: 0, y: 0, width: 960, height: 300 })).toBe(
      'rapp-do:place?node=c%2F%E7%94%BB%E5%B8%83%201&x=0&y=0&width=960&height=300',
    )
  })
})
