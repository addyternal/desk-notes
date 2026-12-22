import { CELL, GAP } from './grid'

interface Box { x: number; y: number; w: number; h: number }

/**
 * Places notes in columns from the top right, where desktop icons are least in the way.
 * Notes keep their rough order: rightmost first, then from the top. Sizes must be on the
 * grid already. All values are CSS pixels from the monitor's corner.
 */
export function tidy<T extends Box>(notes: T[], width: number, height: number): Map<T, { x: number; y: number }> {
  const order = [...notes].sort((a, b) => b.x + b.w / 2 - (a.x + a.w / 2) || a.y - b.y)
  const placed = new Map<T, { x: number; y: number }>()
  let right = Math.floor((width - GAP) / CELL) * CELL
  let y = GAP
  let column: T[] = []
  const finish = () => {
    const w = Math.max(...column.map((n) => n.w))
    // Out of room on the left: the remaining columns overlap there rather than leave the screen.
    for (const n of column) placed.get(n)!.x = Math.max(right - n.w, GAP)
    right -= w + GAP
    column = []
    y = GAP
  }
  for (const n of order) {
    if (column.length && y + n.h > height) finish()
    placed.set(n, { x: 0, y })
    column.push(n)
    y += n.h + GAP
  }
  if (column.length) finish()
  return placed
}
