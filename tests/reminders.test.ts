import { expect, it } from 'vitest'
import { inputValue, presets } from '../src/reminders'
import { fontColor, FONT_COLOR_KEYS, GLASS, glassKey } from '../src/themes'

const labels = (d: Date) => presets(d).map(([l, at]) => `${l} ${at.getDate()} ${at.getHours()}`)

it('offers sensible reminder times', () => {
  // 22 December 2026 is a Tuesday.
  expect(labels(new Date(2026, 11, 22, 23, 30))).toEqual(['In 1 hour 23 0', 'Tomorrow 9:00 23 9', 'Monday 9:00 28 9'])
  expect(labels(new Date(2026, 11, 27, 12))).toEqual(['In 1 hour 27 13', 'Tomorrow 9:00 28 9'])
  expect(labels(new Date(2026, 11, 28, 8)).at(-1)).toBe('Monday 9:00 4 9')
})

it('fills the time field in local time', () => {
  expect(inputValue(new Date(2026, 0, 5, 7, 8))).toBe('2026-01-05T07:08')
})

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
const lum = (c: number[]) => {
  const [r, g, b] = c.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
const contrast = (a: number[], b: number[]) => {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

it('keeps text readable on every glass over a white and a black wallpaper', () => {
  const poor: string[] = []
  for (const [bg, { tint }] of Object.entries(GLASS)) {
    const [r, g, b, a] = tint.match(/[\d.]+/g)!.map(Number)
    for (const wall of [0, 255]) {
      const seen = [r, g, b].map((v) => v * a + wall * (1 - a))
      for (const fg of FONT_COLOR_KEYS) {
        const c = contrast(rgb(fontColor(bg, fg)), seen)
        if (c < (fg === 'auto' ? 4.5 : 3)) poor.push(`${bg}/${fg} on ${wall}: ${c.toFixed(1)}`)
      }
    }
  }
  expect(poor).toEqual([])
})

it('maps colours of older notes', () => {
  expect([glassKey('lemon'), glassKey('sky'), glassKey('teal'), glassKey('?')]).toEqual(['smoke', 'ocean', 'teal', 'smoke'])
})
