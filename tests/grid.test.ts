import { expect, it } from 'vitest'
import { CELL, GAP, snapPosition, snapSize } from '../src/grid'

it('snaps to the nearest cell', () => {
  expect([0, 19, 21, 33, -5].map((v) => snapPosition(v))).toEqual([8, 8, 32, 32, -16])
})

it('stays on the grid at the edges of the screen', () => {
  expect(snapPosition(-30, 0, 700)).toBe(8)
  expect(snapPosition(900, 0, 700)).toBe(680)
})

it('stays within the size limits', () => {
  for (let v = 0; v < 900; v += 7) {
    const w = snapSize(v, 260, 640)
    expect(w).toBeGreaterThanOrEqual(260)
    expect(w).toBeLessThanOrEqual(640)
    expect((w + GAP) % CELL).toBe(0)
  }
})

it('leaves the same gap between neighbours', () => {
  const w = snapSize(300, 260, 640)
  const next = snapPosition(GAP + w + 11)
  expect(next - (GAP + w)).toBe(GAP)
})
