interface Rect { x: number; y: number; w: number; h: number }

/** Room around a note that is being dragged, and the steps in which that room moves along. */
export const REACH = 320
export const STEP = 160

/** `r` with `pad` added on every side, in whole pixels. */
export function grow(r: Rect, pad: number): Rect {
  const x = Math.floor(r.x - pad)
  const y = Math.floor(r.y - pad)
  return { x, y, w: Math.ceil(r.x + r.w + pad) - x, h: Math.ceil(r.y + r.h + pad) - y }
}

/**
 * The area kept open for a note being dragged. It moves in steps, so most mouse moves
 * change nothing, and always reaches at least REACH beyond the note.
 */
export function roomFor(r: Rect): Rect {
  const x = Math.floor((r.x - REACH) / STEP) * STEP
  const y = Math.floor((r.y - REACH) / STEP) * STEP
  const right = Math.ceil((r.x + r.w + REACH) / STEP) * STEP
  const bottom = Math.ceil((r.y + r.h + REACH) / STEP) * STEP
  return { x, y, w: right - x, h: bottom - y }
}

/** Smallest rectangle around both. */
export function around(a: Rect, b: Rect): Rect {
  const x = Math.min(a.x, b.x)
  const y = Math.min(a.y, b.y)
  return { x, y, w: Math.max(a.x + a.w, b.x + b.w) - x, h: Math.max(a.y + a.h, b.y + b.h) - y }
}
