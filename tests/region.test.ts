import { expect, it } from 'vitest'
import { around, grow, REACH, roomFor } from '../src/region'

it('always leaves the full reach around a dragged note, and rarely changes', () => {
  const seen = new Set<string>()
  for (let x = -200; x < 1800; x += 7) {
    const n = { x, y: x / 2, w: 375, h: 380 }
    const r = roomFor(n)
    expect(r.x).toBeLessThanOrEqual(n.x - REACH)
    expect(r.y).toBeLessThanOrEqual(n.y - REACH)
    expect(r.x + r.w).toBeGreaterThanOrEqual(n.x + n.w + REACH)
    expect(r.y + r.h).toBeGreaterThanOrEqual(n.y + n.h + REACH)
    seen.add(JSON.stringify(r))
  }
  expect(seen.size).toBeLessThan(60)
})

it('covers start and end of a glide', () => {
  expect(around({ x: 10, y: 50, w: 20, h: 20 }, { x: 0, y: 80, w: 5, h: 5 })).toEqual({ x: 0, y: 50, w: 30, h: 35 })
  expect(grow({ x: 0.5, y: 1, w: 10, h: 10 }, 2)).toEqual({ x: -2, y: -1, w: 15, h: 14 })
})
