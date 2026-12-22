interface Glass {
  /** Colour laid over the blurred wallpaper. */
  tint: string
  /** Roughly what the glass ends up as, for menus and mixed colours. */
  solid: string
  /** Swatch colour, brighter than the glass so that dark tints can be told apart. */
  chip: string
  dark: boolean
}

// Tints are strong enough to keep text readable whatever the wallpaper is.
export const GLASS: Record<string, Glass> = {
  smoke: { tint: 'rgb(22 24 29 / 0.66)', solid: '#25282e', chip: '#4a4f59', dark: true },
  frost: { tint: 'rgb(250 251 253 / 0.76)', solid: '#eef0f3', chip: '#f4f6f9', dark: false },
  ocean: { tint: 'rgb(12 38 72 / 0.72)', solid: '#1a3a63', chip: '#2f6fc0', dark: true },
  teal: { tint: 'rgb(6 50 54 / 0.72)', solid: '#12454a', chip: '#1f8f94', dark: true },
  forest: { tint: 'rgb(18 48 30 / 0.72)', solid: '#1f4730', chip: '#3a8f5c', dark: true },
  plum: { tint: 'rgb(48 26 72 / 0.72)', solid: '#432b61', chip: '#8054b8', dark: true },
  wine: { tint: 'rgb(72 18 36 / 0.72)', solid: '#602438', chip: '#b8405f', dark: true },
  amber: { tint: 'rgb(76 44 8 / 0.76)', solid: '#5e3d14', chip: '#c98a2b', dark: true },
}

/** Notes made before the glass theme keep a related colour. */
const OLD: Record<string, string> = {
  lemon: 'smoke', peach: 'amber', rose: 'wine', lilac: 'plum', sky: 'ocean', mint: 'forest', paper: 'frost', graphite: 'smoke',
}

/** Font colours come in a light and a dark version, so any of them reads on any glass. */
const FONT_COLORS: Record<string, [onDark: string, onLight: string]> = {
  auto: ['#f4f5f7', '#1a1c21'],
  red: ['#ffb9bd', '#a8232c'],
  amber: ['#ffd27a', '#7d4e00'],
  green: ['#98e6b3', '#166437'],
  blue: ['#9cd0ff', '#1a56b0'],
  purple: ['#dccaff', '#6a33b5'],
}
export const FONT_COLOR_KEYS = Object.keys(FONT_COLORS)

export const TYPEFACES: Record<string, { label: string; css: string; size: string }> = {
  sans: { label: 'Clean', css: "'Figtree Variable', 'Segoe UI', sans-serif", size: '14px' },
  serif: { label: 'Serif', css: "'Newsreader Variable', Georgia, serif", size: '16px' },
  hand: { label: 'Handwritten', css: "Kalam, 'Segoe Print', cursive", size: '15px' },
  mono: { label: 'Mono', css: "'JetBrains Mono Variable', Consolas, monospace", size: '13px' },
}

export const glassKey = (key: string) => (key in GLASS ? key : (OLD[key] ?? 'smoke'))
export const glass = (key: string) => GLASS[glassKey(key)]
export const typeface = (key: string) => TYPEFACES[key] ?? TYPEFACES.sans
export const fontColor = (bg: string, fg: string) => (FONT_COLORS[fg] ?? FONT_COLORS.auto)[glass(bg).dark ? 0 : 1]

const fmt = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })
export const when = (ms: number) => fmt.format(ms)
const dayTime = new Intl.DateTimeFormat(undefined, { weekday: 'short', day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' })
export const whenShort = (ms: number) => dayTime.format(ms)
