/** Notes snap to CELL steps and stop GAP short, which leaves an even gutter between them. */
export const CELL = 24
export const GAP = 8

/** Nearest grid position from `min` to `max`, in pixels from the edge of the monitor. */
export function snapPosition(v: number, min = -Infinity, max = Infinity) {
  const step = Math.round((v - GAP) / CELL)
  return Math.min(Math.max(step, Math.ceil((min - GAP) / CELL)), Math.floor((max - GAP) / CELL)) * CELL + GAP
}

/** Nearest grid size between `min` and `max`. */
export function snapSize(v: number, min: number, max: number) {
  const steps = Math.round((v + GAP) / CELL)
  const lo = Math.ceil((min + GAP) / CELL)
  const hi = Math.floor((max + GAP) / CELL)
  return Math.min(Math.max(steps, lo), hi) * CELL - GAP
}
