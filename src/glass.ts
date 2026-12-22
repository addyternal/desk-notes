import { invoke } from '@tauri-apps/api/core'

interface Rect { x: number; y: number; w: number; h: number }
interface Wallpaper {
  monitors: { rect: Rect; path: string }[]
  position: number; color: string; stamp: string
}

// Windows cannot blur what is behind part of a window, and notes always lie directly on
// the wallpaper. So the wallpaper is blurred once, small, and every note shows its piece.
const SCALE = 1 / 8
let stamp = ''
const CACHE = 'glass'

function use(image: string) {
  document.documentElement.style.setProperty('--wall', `url("${image}")`)
}

/** Shows the glass made last time, at once. `refreshGlass` then checks it is still right. */
export function restoreGlass() {
  try {
    const saved = JSON.parse(localStorage.getItem(CACHE) ?? 'null')
    if (saved?.size !== `${innerWidth}x${innerHeight}`) return
    stamp = saved.stamp
    use(saved.image)
  } catch {
    localStorage.removeItem(CACHE)
  }
}

function draw(g: OffscreenCanvasRenderingContext2D, img: ImageBitmap, r: Rect, position: number) {
  const contain = Math.min(r.w / img.width, r.h / img.height)
  const cover = Math.max(r.w / img.width, r.h / img.height)
  if (position === 1) {
    for (let y = r.y; y < r.y + r.h; y += img.height) {
      for (let x = r.x; x < r.x + r.w; x += img.width) g.drawImage(img, x, y)
    }
    return
  }
  const k = position === 0 ? 1 : position === 3 ? contain : cover
  const w = position === 2 ? r.w : img.width * k
  const h = position === 2 ? r.h : img.height * k
  g.drawImage(img, r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h)
}

/** Prepares the frosted wallpaper. Does nothing when it has not changed. */
export async function refreshGlass(origin: [number, number], force = false) {
  const wall = await invoke<Wallpaper>('wallpaper')
  if (!force && wall.stamp === stamp) return
  const w = Math.ceil(innerWidth * devicePixelRatio * SCALE)
  const h = Math.ceil(innerHeight * devicePixelRatio * SCALE)
  const sharp = new OffscreenCanvas(w, h)
  const g = sharp.getContext('2d')!
  g.fillStyle = wall.color || '#000'
  g.fillRect(0, 0, w, h)
  g.setTransform(SCALE, 0, 0, SCALE, -origin[0] * SCALE, -origin[1] * SCALE)

  const images = new Map<string, ImageBitmap>()
  for (const path of new Set(wall.monitors.map((m) => m.path).filter(Boolean))) {
    try {
      images.set(path, await createImageBitmap(new Blob([await invoke<ArrayBuffer>('wallpaper_image', { path })])))
    } catch (e) {
      console.warn('wallpaper not readable', e)
    }
  }
  const span = wall.position === 5 && wall.monitors.length > 1
  const all = wall.monitors.map((m) => m.rect)
  const left = Math.min(...all.map((r) => r.x))
  const top = Math.min(...all.map((r) => r.y))
  const whole = { x: left, y: top, w: Math.max(...all.map((r) => r.x + r.w)) - left, h: Math.max(...all.map((r) => r.y + r.h)) - top }
  for (const { rect, path } of wall.monitors) {
    const img = images.get(path)
    if (!img) continue
    g.save()
    g.beginPath()
    g.rect(rect.x, rect.y, rect.w, rect.h)
    g.clip()
    draw(g, img, span ? whole : rect, wall.position)
    g.restore()
  }
  for (const img of images.values()) img.close()

  const soft = Object.assign(document.createElement('canvas'), { width: w, height: h })
  const s = soft.getContext('2d')!
  s.drawImage(sharp, 0, 0) // under the blur, which fades out at the edges
  s.filter = 'blur(4px) saturate(1.5)'
  s.drawImage(sharp, 0, 0)
  const image = soft.toDataURL('image/webp', 0.85)
  use(image)
  stamp = wall.stamp
  localStorage.setItem(CACHE, JSON.stringify({ stamp, image, size: `${innerWidth}x${innerHeight}` }))
}
