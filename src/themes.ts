/** Note backgrounds. `ink` is the font colour used when the note's font is "auto". */
export const BACKGROUNDS: Record<string, { hex: string; ink: string }> = {
  lemon: { hex: '#fff1a6', ink: '#3a3210' },
  peach: { hex: '#ffd9bd', ink: '#432512' },
  rose: { hex: '#ffcfd8', ink: '#451a24' },
  lilac: { hex: '#e3d5fb', ink: '#2d1f4a' },
  sky: { hex: '#cbe5fb', ink: '#14304a' },
  mint: { hex: '#cdefd3', ink: '#143a1f' },
  paper: { hex: '#fafaf7', ink: '#25272b' },
  graphite: { hex: '#2c2f35', ink: '#eceef1' },
}

export const FONTS: Record<string, string> = {
  black: '#16181c',
  white: '#ffffff',
  red: '#b3261e',
  blue: '#1f5fd0',
  green: '#1c7a3e',
  purple: '#7a35c2',
}

export const background = (key: string) => BACKGROUNDS[key] ?? BACKGROUNDS.lemon
export const fontColor = (bg: string, fg: string) => FONTS[fg] ?? background(bg).ink

const fmt = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })
export const when = (ms: number) => fmt.format(ms)
