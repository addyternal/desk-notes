import { expect, it } from 'vitest'
import { CELL, GAP } from '../src/grid'
import { tidy } from '../src/tidy'

const box = (x: number, y: number, w = 280, h = 304) => ({ x, y, w, h })
const overlap = (a: ReturnType<typeof box>, b: ReturnType<typeof box>) =>
  a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h

it('separates a pile of notes, on the grid and on screen', () => {
  const pile = [box(900, 40), box(910, 50, 376, 184), box(500, 300), box(880, 200, 304, 472), box(520, 90), box(100, 5)]
  const at = tidy(pile, 1536, 816)
  const now = pile.map((n) => ({ ...n, ...at.get(n)! }))
  now.forEach((a, i) => {
    expect([(a.x - GAP) % CELL, (a.y - GAP) % CELL]).toEqual([0, 0])
    expect(a.x >= 0 && a.y >= 0 && a.x + a.w <= 1536 && a.y + a.h <= 816).toBe(true)
    now.slice(i + 1).forEach((b) => expect(overlap(a, b)).toBe(false))
  })
})

it('changes nothing when used twice', () => {
  const notes = [box(900, 40), box(910, 50), box(500, 300)]
  const once = tidy(notes, 1536, 816)
  const moved = notes.map((n) => ({ ...n, ...once.get(n)! }))
  const twice = tidy(moved, 1536, 816)
  moved.forEach((m) => expect(twice.get(m)).toEqual({ x: m.x, y: m.y }))
})

it('keeps notes on screen when there are too many', () => {
  const many = Array.from({ length: 30 }, (_, i) => box(i * 9, i * 7))
  for (const p of tidy(many, 1536, 816).values()) expect(p.x).toBeGreaterThanOrEqual(0)
})

it('copes with none, and with a note taller than the screen', () => {
  expect(tidy([], 1536, 816).size).toBe(0)
  expect([...tidy([box(5, 5, 280, 900), box(0, 0)], 1536, 816).values()].map((p) => p.y)).toEqual([GAP, GAP])
})
