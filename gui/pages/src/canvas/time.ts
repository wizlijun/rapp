// Times as people read them (plan B, B4 and B5): in the device's own time zone, only as much of the date as the day needs.

const pad = (n: number) => String(n).padStart(2, '0')
const hm = (d: Date) => `${pad(d.getHours())}:${pad(d.getMinutes())}`
const md = (d: Date) => `${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
const sameDay = (a: Date, b: Date) =>
  a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate()

/** Moment t (Unix seconds) against ref, "today": HH:MM the same day, MM-DD HH:MM the same year, else YYYY-MM-DD HH:MM. */
export function localTime(t: number, ref: number): string {
  const d = new Date(t * 1000)
  const r = new Date(ref * 1000)
  if (sameDay(d, r)) return hm(d)
  if (d.getFullYear() === r.getFullYear()) return `${md(d)} ${hm(d)}`
  return `${d.getFullYear()}-${md(d)} ${hm(d)}`
}

const H = 3600
const D = 86400
const MAX = 8

/** A step between ticks: its nominal length, for picking one, and how it counts. */
interface Step {
  len: number
  unit: 'hour' | 'day' | 'week' | 'month'
  n: number
}

const STEPS: Step[] = [
  ...[1, 3, 6, 12].map((n): Step => ({ len: n * H, unit: 'hour', n })),
  ...[1, 2].map((n): Step => ({ len: n * D, unit: 'day', n })),
  ...[1, 2].map((n): Step => ({ len: n * 7 * D, unit: 'week', n })),
  { len: 30 * D, unit: 'month', n: 1 },
  { len: 91 * D, unit: 'month', n: 3 },
]

/** Where the step's ticks count from: local midnight of from's day, the Monday of its week, the 1st of its month (every
 *  third month from January). */
function anchor(from: number, s: Step): Date {
  const d = new Date(from * 1000)
  if (s.unit === 'month') return new Date(d.getFullYear(), Math.floor(d.getMonth() / s.n) * s.n, 1)
  const day = new Date(d.getFullYear(), d.getMonth(), d.getDate())
  if (s.unit === 'week') day.setDate(day.getDate() - ((day.getDay() + 6) % 7))
  return day
}

/** The k-th tick from the anchor, counted on the local calendar. */
function nth(a: Date, s: Step, k: number): Date {
  const [y, m, d] = [a.getFullYear(), a.getMonth(), a.getDate()]
  switch (s.unit) {
    case 'hour': return new Date(y, m, d, k * s.n)
    case 'day': return new Date(y, m, d + k * s.n)
    case 'week': return new Date(y, m, d + k * 7 * s.n)
    default: return new Date(y, m + k * s.n, 1)
  }
}

/** The step's ticks in [from, to], stopping once there are more than MAX. */
function moments(from: number, to: number, s: Step): Date[] {
  const a = anchor(from, s)
  let k = 0
  while (nth(a, s, k).getTime() < from * 1000) k++
  const out: Date[] = []
  for (let t = nth(a, s, k); t.getTime() <= to * 1000 && out.length <= MAX; t = nth(a, s, ++k)) out.push(t)
  return out
}

/** The ticks of a time axis from from to to: at most 8, on the first step of 1, 3, 6, 12 hours, 1, 2, 7, 14 days, 1, 3
 *  months that keeps to that, aligned in local time. Labels: under a day, MM-DD HH:MM on the first tick and where the date
 *  changes, else HH:MM; days and weeks MM-DD; months YYYY-MM. */
export function ticks(from: number, to: number): { at: number; label: string }[] {
  if (to < from) return []
  let picked: { s: Step; ds: Date[] } | undefined
  for (const s of STEPS) {
    if ((to - from) / s.len > MAX) continue
    const ds = moments(from, to, s)
    picked = { s, ds }
    if (ds.length <= MAX) break
  }
  if (!picked) return []
  const { s, ds } = picked
  return ds.slice(0, MAX).map((d, i) => {
    let label: string
    if (s.unit === 'hour') label = i === 0 || !sameDay(d, ds[i - 1]) ? `${md(d)} ${hm(d)}` : hm(d)
    else if (s.unit === 'month') label = `${d.getFullYear()}-${pad(d.getMonth() + 1)}`
    else label = md(d)
    return { at: d.getTime() / 1000, label }
  })
}
