import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Editor } from '@tiptap/core'
import { createEditor, type Hooks, insertImages, insertMarkdown, LIMIT } from './editor'
import { CELL, GAP, snapPosition, snapSize } from './grid'
import { icons } from './icons'
import { storeImage } from './images'
import { refreshGlass, restoreGlass } from './glass'
import { around, grow, roomFor } from './region'
import { inputValue, presets } from './reminders'
import { tidy } from './tidy'
import { FONT_COLOR_KEYS, fontColor, GLASS, glass, glassKey, typeface, TYPEFACES, when, whenShort } from './themes'

interface NoteData {
  id: number; title: string; doc: string; bg: string; fg: string
  x: number | null; y: number | null; w: number; h: number; z: number; updatedAt: number
  font: string; remindAt: number | null; ringing: boolean
}
type Reminder = Pick<NoteData, 'remindAt' | 'ringing'>
interface Rect { x: number; y: number; w: number; h: number }
interface Boot { notes: NoteData[]; areas: Areas; firstRun: boolean; grid: boolean; error?: string }
interface Spot { x: number; y: number; w: number; h: number }
interface Areas { origin: [number, number]; monitors: Rect[] }

const MIN = { w: 260, h: 180 }
const MAX = { w: 640, h: 720 }
const SHADOW = 13
/** How much of the top bar always stays on screen. */
const HANDLE = { w: 80, h: 34 }
const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), Math.max(lo, hi))

const notes = new Map<number, Note>()
let areas: Areas = { origin: [0, 0], monitors: [] }
let topZ = 0
let grid = true
const desk = document.getElementById('desk')!

/** The next frame, or soon anyway: frames may pause while other windows cover the desktop. */
const nextFrame = () => new Promise<void>((done) => {
  requestAnimationFrame(() => done())
  setTimeout(done, 100)
})

// ---- Which parts of the desktop the notes occupy ----

// The surface always has a region, also while notes move. Without one it is a window over
// the whole screen, which Windows may stop drawing until the region is back.
let moving = false
/** The note under the mouse during a drag. */
let held: Note | null = null
/** Where gliding notes set off from. */
let from = new Map<number, Rect>()
let regionQueued = false
let lastRegion = ''

function updateRegion() {
  if (regionQueued) return
  regionQueued = true
  void nextFrame().then(() => {
    regionQueued = false
    const pad = SHADOW * devicePixelRatio
    const rects = [...notes.values()].map((n) => {
      const start = from.get(n.id)
      if (n === held) return roomFor(n.area())
      return grow(start ? around(start, n.area()) : n.area(), pad)
    })
    const key = JSON.stringify(rects)
    previewSoon()
    if (key === lastRegion) return
    lastRegion = key
    void invoke('set_region', { rects })
  })
}

// ---- Picture for the next start ----

let previewTimer = 0

/** Has the notes photographed once they have been left alone for a moment. */
function previewSoon() {
  clearTimeout(previewTimer)
  previewTimer = window.setTimeout(() => {
    // Not with a caret and toolbar in view. Leaving the note comes back here.
    if (!document.hasFocus() && !moving) void invoke('take_preview')
  }, 2000)
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = '', props: object = {}): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag)
  e.className = cls
  Object.assign(e, props)
  return e
}

function button(cls: string, label: string, html: string, run: () => void) {
  const b = el('button', cls, { type: 'button', title: label, innerHTML: html, onclick: run })
  b.setAttribute('aria-label', label)
  // Keeps the caret and selection where they are in the text.
  b.addEventListener('pointerdown', (e) => e.preventDefault())
  b.addEventListener('mousedown', (e) => e.preventDefault())
  return b
}

class Note {
  readonly id: number
  /** Position in physical virtual-desktop pixels, size in CSS pixels. */
  x: number; y: number; w: number; h: number
  private bg: string; private fg: string; private font: string; private z: number
  private reminder: Reminder = { remindAt: null, ringing: false }
  private updatedAt: number
  private root = el('section', 'note')
  private title = el('input', 'title', { placeholder: 'Untitled', maxLength: 200, spellcheck: false })
  private body = el('div', 'body')
  private foot = el('footer', 'foot')
  private info = el('span', 'msg')
  private count = el('span')
  private tools = el('div', 'bar tools')
  private cells = el('div', 'bar cells', { hidden: true })
  private linkbar = el('form', 'bar linkbar', { hidden: true })
  private linkInput = el('input', '', { placeholder: 'https://…', spellcheck: false })
  private palette = el('div', 'bar palette', { hidden: true })
  private remind = el('div', 'bar remind', { hidden: true })
  private due = el('div', 'bar due', { hidden: true })
  private glass = el('div', 'glass')
  private marks: [HTMLElement, () => boolean][] = []
  private hooks: Hooks
  editor: Editor

  private dirty = false
  private saving: Promise<void> = Promise.resolve()
  private contentTimer = 0
  private layoutTimer = 0
  private messageTimer = 0

  constructor(d: NoteData) {
    this.id = d.id
    this.w = clamp(d.w, MIN.w, MAX.w)
    this.h = clamp(d.h, MIN.h, MAX.h)
    this.bg = glassKey(d.bg)
    this.font = d.font
    this.fg = d.fg
    this.z = d.z
    this.updatedAt = d.updatedAt
    topZ = Math.max(topZ, d.z)
    const spot = d.x === null || d.y === null ? freeSpot(this.w) : { x: d.x, y: d.y }
    this.x = spot.x
    this.y = spot.y
    this.title.value = d.title
    this.root.setAttribute('aria-label', 'Note')

    this.hooks = {
      onChange: () => this.changed(),
      onState: () => this.showState(),
      onLimit: () => this.say(`Limit of ${LIMIT.toLocaleString()} characters reached`),
      onLink: (url) => void invoke('open_link', { url }).catch((e) => this.say(String(e))),
      storeImages: (files) => this.storeImages(files),
    }
    this.editor = createEditor(this.body, d.doc ? JSON.parse(d.doc) : null, this.hooks)

    this.build()
    this.showReminder(d)
    this.paint()
    if (d.x === null && grid) this.align()
    this.place()
    this.showInfo()
    desk.append(this.root)
    if (d.x === null) this.layoutChanged()
  }

  private build() {
    const head = el('header', 'head')
    head.append(
      this.title,
      button('icon', 'New note', icons.plus, () => void newNote(this.bg)),
      button('icon', 'Reminder', icons.bell, () => this.toggleRemind()),
      button('icon', 'Colours and font', icons.color, () => {
        this.remind.hidden = true
        this.palette.hidden = !this.palette.hidden
      }),
      button('icon', 'Notes manager', icons.manager, () => void invoke('open_manager')),
      button('icon', 'Close (kept in notes manager)', icons.close, () => void this.close()),
    )
    this.buildTools()
    this.buildPalette()

    this.linkbar.append(
      this.linkInput,
      el('button', 'text', { type: 'submit', textContent: 'Apply' }),
      button('text', 'Remove link', 'Remove', () => this.applyLink('')),
    )
    this.linkbar.onsubmit = (e) => {
      e.preventDefault()
      this.applyLink(this.linkInput.value.trim())
    }
    this.linkInput.onkeydown = (e) => {
      if (e.key !== 'Escape') return
      this.linkbar.hidden = true
      this.editor.commands.focus()
    }

    this.foot.append(this.info, this.count)
    this.root.append(
      this.glass, head, this.palette, this.remind, this.body, this.linkbar, this.cells, this.tools, this.due, this.foot,
    )
    for (const side of ['n', 's', 'w', 'e', 'nw', 'ne', 'sw', 'se']) {
      const grip = el('i', `grip ${side}`)
      grip.addEventListener('pointerdown', (e) => this.startResize(e, side))
      this.root.append(grip)
    }

    this.root.addEventListener('pointerdown', () => this.raise(), true)
    this.root.addEventListener('focusout', () => void this.flush())
    this.root.addEventListener('keydown', (e) => {
      if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        this.editLink()
      }
    })
    head.addEventListener('pointerdown', (e) => this.startMove(e))
    this.title.addEventListener('input', () => this.changed())
    this.title.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter') return
      e.preventDefault()
      this.editor.commands.focus('start')
    })
    // Clicking the empty space under the text puts the caret at the end.
    this.body.addEventListener('mousedown', (e) => {
      if (e.target !== this.body) return
      e.preventDefault()
      this.editor.commands.focus('end')
    })
  }

  private buildTools() {
    const c = () => this.editor.chain().focus()
    const add = (label: string, html: string, run: () => void, on?: () => boolean) => {
      const b = button('icon', label, html, run)
      if (on) this.marks.push([b, on])
      this.tools.append(b)
    }
    const is = (name: string) => () => this.editor.isActive(name)
    add('Bold (Ctrl+B)', '<b>B</b>', () => c().toggleBold().run(), is('bold'))
    add('Italic (Ctrl+I)', '<i>I</i>', () => c().toggleItalic().run(), is('italic'))
    add('Underline (Ctrl+U)', '<u>U</u>', () => c().toggleUnderline().run(), is('underline'))
    add('Strikethrough', '<s>S</s>', () => c().toggleStrike().run(), is('strike'))
    add('Heading (click again for the next size)', 'H', () => {
      const level = (this.editor.getAttributes('heading').level ?? 0) as number
      if (level >= 3) c().setParagraph().run()
      else c().setHeading({ level: (level + 1) as 1 | 2 | 3 }).run()
    }, is('heading'))
    add('Bullet list', icons.bullet, () => c().toggleBulletList().run(), is('bulletList'))
    add('Numbered list', icons.ordered, () => c().toggleOrderedList().run(), is('orderedList'))
    add('Checklist', icons.task, () => c().toggleTaskList().run(), is('taskList'))
    add('Link (Ctrl+K)', icons.link, () => this.editLink(), is('link'))
    add('Image', icons.image, () => this.pickImage())
    add('Table', icons.table, () => c().insertTable({ rows: 3, cols: 2, withHeaderRow: true }).run(), is('table'))
    add('Horizontal line', icons.rule, () => c().setHorizontalRule().run())

    const cell = (label: string, text: string, run: () => void) => this.cells.append(button('text', label, text, run))
    cell('Add row below', '+ Row', () => c().addRowAfter().run())
    cell('Add column to the right', '+ Col', () => c().addColumnAfter().run())
    cell('Delete row', '− Row', () => c().deleteRow().run())
    cell('Delete column', '− Col', () => c().deleteColumn().run())
    cell('Delete table', 'Delete', () => c().deleteTable().run())
  }

  private buildPalette() {
    const row = (items: HTMLElement[]) => {
      const r = el('div')
      r.append(...items)
      this.palette.append(r)
    }
    const swatch = (cls: string, label: string, color: string, text: string, pick: () => void, on: () => boolean) => {
      const b = button(`swatch ${cls}`, label, text, () => {
        pick()
        this.paint()
        this.layoutChanged()
      })
      b.style.setProperty('--c', color)
      this.marks.push([b, on])
      return b
    }
    row(Object.entries(GLASS).map(([key, { chip }]) =>
      swatch('', `Background: ${key}`, chip, '', () => (this.bg = key), () => this.bg === key)))
    row(FONT_COLOR_KEYS.map((key) =>
      swatch('font', `Font colour: ${key}`, `var(--font-${key})`, 'A', () => (this.fg = key), () => this.fg === key)))
    row(Object.entries(TYPEFACES).map(([key, { label, css }]) => {
      const b = button('text', `Font: ${label}`, label, () => {
        this.font = key
        this.paint()
        this.layoutChanged()
      })
      b.style.fontFamily = css
      this.marks.push([b, () => typeface(this.font) === TYPEFACES[key]])
      return b
    }))
    row([button('text', 'Copy the note as markdown', 'Copy as markdown', () => void this.copyMarkdown())])
  }

  // ---- Reminder ----

  private toggleRemind() {
    this.palette.hidden = true
    this.remind.hidden = !this.remind.hidden
    if (this.remind.hidden) return
    const now = new Date()
    const time = el('input', '', {
      type: 'datetime-local', min: inputValue(now), required: true,
      value: inputValue(new Date(this.reminder.remindAt ?? now.getTime() + 3_600_000)),
    })
    time.setAttribute('aria-label', 'Reminder date and time')
    const form = el('form')
    form.append(time, el('button', 'text', { type: 'submit', textContent: 'Set' }))
    form.onsubmit = (e) => {
      e.preventDefault()
      void this.setReminder(new Date(time.value).getTime())
    }
    this.remind.replaceChildren(
      ...presets(now).map(([label, at]) => button('text', `Remind me: ${label}`, label, () => void this.setReminder(at.getTime()))),
      form,
    )
  }

  private async setReminder(at: number | null) {
    this.remind.hidden = true
    try {
      // The notification quotes the note, so it needs the latest text.
      await this.flush()
      await invoke('set_reminder', { id: this.id, at })
    } catch (e) {
      this.say(`Reminder not saved: ${e}`)
    }
  }

  showReminder({ remindAt, ringing }: Reminder) {
    this.reminder = { remindAt, ringing }
    this.due.hidden = !remindAt && !ringing
    this.due.classList.toggle('ringing', ringing)
    const text = el('span', '', { textContent: ringing ? 'Reminder' : remindAt ? whenShort(remindAt) : '' })
    const snooze = button('text', 'Remind me again in 10 minutes', '10 min', () => void this.setReminder(Date.now() + 600_000))
    this.due.innerHTML = icons.bell
    this.due.append(
      text,
      ...(ringing ? [snooze] : []),
      button('text', ringing ? 'Done' : 'Cancel reminder', ringing ? 'Done' : 'Cancel', () => void this.setReminder(null)),
    )
  }

  // ---- Look and state ----

  private paint() {
    const s = this.root.style
    const { solid, tint, dark } = glass(this.bg)
    const face = typeface(this.font)
    this.root.classList.toggle('light', !dark)
    s.setProperty('--bg', solid)
    s.setProperty('--tint', tint)
    s.setProperty('--face', face.css)
    s.setProperty('--size', face.size)
    s.setProperty('--fg', fontColor(this.bg, this.fg))
    for (const key of FONT_COLOR_KEYS) s.setProperty(`--font-${key}`, fontColor(this.bg, key))
    this.showState()
  }

  private stateQueued = false
  private showState() {
    if (this.stateQueued) return
    this.stateQueued = true
    requestAnimationFrame(() => {
      this.stateQueued = false
      if (this.editor.isDestroyed) return
      for (const [b, on] of this.marks) b.classList.toggle('on', on())
      this.cells.hidden = !this.editor.isActive('table')
      const n = this.editor.state.doc.textContent.length
      this.count.textContent = `${n.toLocaleString()} / ${LIMIT.toLocaleString()}`
    })
  }

  private showInfo() {
    this.info.textContent = `Updated ${when(this.updatedAt)}`
  }

  private say(text: string) {
    this.info.textContent = text
    clearTimeout(this.messageTimer)
    this.messageTimer = window.setTimeout(() => this.showInfo(), 4000)
  }

  flash() {
    this.root.classList.remove('flash')
    void this.root.offsetWidth
    this.root.classList.add('flash')
  }

  // ---- Placement ----

  /** The monitor the top bar is on, or the nearest one. */
  private monitor(): Rect | undefined {
    const s = devicePixelRatio
    const cx = this.x + (this.w * s) / 2
    const cy = this.y + 14 * s
    const away = (m: Rect) => Math.hypot(cx - clamp(cx, m.x, m.x + m.w), cy - clamp(cy, m.y, m.y + m.h))
    return [...areas.monitors].sort((a, b) => away(a) - away(b))[0]
  }

  /** Lines the note up with the grid of its monitor. `side` is the edge being resized. */
  private snap(side = '') {
    const m = this.monitor()
    if (!m) return
    const s = devicePixelRatio
    // The edge that is not being dragged is already where it belongs.
    const right = this.x + this.w * s
    const bottom = this.y + this.h * s
    if (/[ew]/.test(side)) this.w = snapSize(this.w, MIN.w, MAX.w)
    if (/[ns]/.test(side)) this.h = snapSize(this.h, MIN.h, MAX.h)
    if (side.includes('w')) this.x = Math.round(right - this.w * s)
    if (side.includes('n')) this.y = Math.round(bottom - this.h * s)
    if (side) return
    this.x = Math.round(m.x + snapPosition((this.x - m.x) / s, HANDLE.w - this.w, m.w / s - HANDLE.w) * s)
    this.y = Math.round(m.y + snapPosition((this.y - m.y) / s, 0, m.h / s - HANDLE.h) * s)
  }

  /** What it covers, in physical pixels of the surface. */
  area(): Rect {
    const s = devicePixelRatio
    return { x: this.x - areas.origin[0], y: this.y - areas.origin[1], w: this.w * s, h: this.h * s }
  }

  /** Brings size and position onto the grid. */
  align() {
    this.snap('se')
    this.snap()
  }

  /** The monitor it is on, and where on that monitor, in CSS pixels. */
  spot() {
    const m = this.monitor() ?? { x: 0, y: 0, w: innerWidth, h: innerHeight }
    const s = devicePixelRatio
    return { m, box: { x: (this.x - m.x) / s, y: (this.y - m.y) / s, w: this.w, h: this.h } }
  }

  moveTo(to: Partial<Spot>) {
    Object.assign(this, to)
    this.place()
    this.layoutChanged()
  }

  /** Draws the note at its position, brought back into view if its monitor is gone. */
  place() {
    const s = devicePixelRatio
    const m = this.monitor()
    if (m) {
      this.x = Math.round(clamp(this.x, m.x - (this.w - HANDLE.w) * s, m.x + m.w - HANDLE.w * s))
      this.y = Math.round(clamp(this.y, m.y, m.y + m.h - HANDLE.h * s))
    }
    this.draw()
  }

  private draw() {
    const s = devicePixelRatio
    const st = this.root.style
    const x = (this.x - areas.origin[0]) / s
    const y = (this.y - areas.origin[1]) / s
    st.transform = `translate(${x}px, ${y}px)`
    this.glass.style.cssText = `width:${innerWidth}px;height:${innerHeight}px;transform:translate(${-x}px,${-y}px)`
    st.width = `${this.w}px`
    st.height = `${this.h}px`
    st.zIndex = String(this.z)
    updateRegion()
  }

  raise() {
    if (this.z === topZ && [...notes.values()].every((n) => n === this || n.z < topZ)) return
    this.z = ++topZ
    this.root.style.zIndex = String(this.z)
    this.layoutChanged()
  }

  /** Runs a pointer gesture, with room around the note so that it is never cut off. */
  private gesture(e: PointerEvent, move: (dx: number, dy: number) => void, side = '', tap?: () => void) {
    if (e.button !== 0) return
    const target = e.currentTarget as HTMLElement
    const { screenX, screenY, pointerId } = e
    let started = false
    held = this
    updateRegion()
    const onMove = (ev: PointerEvent) => {
      const dx = ev.screenX - screenX
      const dy = ev.screenY - screenY
      if (!started) {
        if (Math.hypot(dx, dy) < 4) return
        started = true
        moving = true
      }
      move(dx, dy)
      const snapping = grid && !ev.altKey // Alt places a note freely
      desk.classList.toggle('grid', snapping)
      if (snapping) this.snap(side)
      this.draw()
    }
    const end = () => {
      target.removeEventListener('pointermove', onMove)
      target.removeEventListener('pointerup', end)
      target.removeEventListener('pointercancel', end)
      moving = false
      held = null
      updateRegion()
      desk.classList.remove('grid')
      if (started) {
        this.place()
        this.layoutChanged()
      } else tap?.()
    }
    target.setPointerCapture(pointerId)
    target.addEventListener('pointermove', onMove)
    target.addEventListener('pointerup', end)
    target.addEventListener('pointercancel', end)
  }

  private startMove(e: PointerEvent) {
    if ((e.target as HTMLElement).closest('button')) return
    // A title being edited keeps normal text selection.
    if (e.target === this.title && document.activeElement === this.title) return
    e.preventDefault()
    const { x, y } = this
    const s = devicePixelRatio
    this.gesture(
      e,
      (dx, dy) => {
        this.x = Math.round(x + dx * s)
        this.y = Math.round(y + dy * s)
      },
      '',
      () => e.target === this.title && this.title.focus(),
    )
  }

  private startResize(e: PointerEvent, side: string) {
    e.preventDefault()
    e.stopPropagation()
    const { x, y, w, h } = this
    const s = devicePixelRatio
    this.gesture(e, (dx, dy) => {
      if (side.includes('e')) this.w = Math.round(clamp(w + dx, MIN.w, MAX.w))
      if (side.includes('s')) this.h = Math.round(clamp(h + dy, MIN.h, MAX.h))
      if (side.includes('w')) {
        this.w = Math.round(clamp(w - dx, MIN.w, MAX.w))
        this.x = Math.round(x + (w - this.w) * s)
      }
      if (side.includes('n')) {
        this.h = Math.round(clamp(h - dy, MIN.h, MAX.h))
        this.y = Math.round(y + (h - this.h) * s)
      }
    }, side)
  }

  // ---- Links and images ----

  private editLink() {
    this.linkInput.value = this.editor.getAttributes('link').href ?? ''
    this.linkbar.hidden = false
    this.linkInput.focus()
    this.linkInput.select()
  }

  private applyLink(value: string) {
    this.linkbar.hidden = true
    const c = this.editor.chain().focus().extendMarkRange('link')
    if (!value) return void c.unsetLink().run()
    const href = /^(https?:|mailto:)/i.test(value) ? value : `https://${value}`
    if (this.editor.state.selection.empty && !this.editor.isActive('link')) {
      c.insertContent({ type: 'text', text: value, marks: [{ type: 'link', attrs: { href } }] }).run()
    } else c.setLink({ href }).run()
  }

  private pickImage() {
    const input = el('input', '', { type: 'file', accept: 'image/*', multiple: true })
    input.onchange = () => void insertImages(this.editor, [...(input.files ?? [])], this.hooks)
    input.click()
  }

  private async storeImages(files: Blob[]): Promise<string[]> {
    const done = await Promise.allSettled(files.map(storeImage))
    if (done.some((r) => r.status === 'rejected')) this.say('That image could not be added')
    return done.flatMap((r) => (r.status === 'fulfilled' ? [r.value] : []))
  }

  /** Images pasted inside formatted text arrive embedded. Moves them into the image store. */
  private async extractImages() {
    const embedded = new Set<string>()
    this.editor.state.doc.descendants((n) => {
      if (n.type.name === 'image' && /^(data|blob):/.test(n.attrs.src)) embedded.add(n.attrs.src)
    })
    for (const src of embedded) {
      const blob = await fetch(src).then((r) => r.blob()).catch(() => null)
      const [url] = blob ? await this.storeImages([blob]) : []
      if (this.editor.isDestroyed) return
      const tr = this.editor.state.tr.setMeta('addToHistory', false)
      this.editor.state.doc.descendants((n, pos) => {
        if (n.type.name !== 'image' || n.attrs.src !== src) return
        if (url) tr.setNodeMarkup(tr.mapping.map(pos), null, { ...n.attrs, src: url })
        else tr.delete(tr.mapping.map(pos), tr.mapping.map(pos + n.nodeSize))
      })
      this.editor.view.dispatch(tr)
    }
  }

  private async copyMarkdown() {
    const title = this.title.value.trim()
    await navigator.clipboard.writeText((title ? `# ${title}\n\n` : '') + this.editor.getMarkdown())
    this.say('Copied as markdown')
  }

  // ---- Saving ----

  private changed() {
    this.dirty = true
    clearTimeout(this.contentTimer)
    this.contentTimer = window.setTimeout(() => void this.flush(), 400)
  }

  /** Writes unsaved text. Saves of one note run one after another, so none can overtake. */
  flush(): Promise<void> {
    clearTimeout(this.contentTimer)
    this.saving = this.saving.then(async () => {
      if (!this.dirty) return
      await this.extractImages()
      if (this.editor.isDestroyed) return
      this.dirty = false
      const content = {
        title: this.title.value,
        doc: JSON.stringify(this.editor.getJSON()),
        markdown: this.editor.getMarkdown(),
        text: this.editor.getText({ blockSeparator: '\n' }),
      }
      try {
        previewSoon()
        this.updatedAt = await invoke<number>('save_content', { id: this.id, content })
        this.showInfo()
      } catch (e) {
        this.say(`Not saved, retrying: ${e}`)
        this.dirty = true
        clearTimeout(this.contentTimer)
        this.contentTimer = window.setTimeout(() => void this.flush(), 3000)
      }
    })
    return this.saving
  }

  private layoutChanged() {
    previewSoon()
    clearTimeout(this.layoutTimer)
    this.layoutTimer = window.setTimeout(() => void this.saveLayout(), 250)
  }

  async saveLayout() {
    clearTimeout(this.layoutTimer)
    const { bg, fg, font, x, y, w, h, z } = this
    await invoke('save_layout', { id: this.id, layout: { bg, fg, font, x, y, w, h, z } }).catch((e) => this.say(String(e)))
  }

  private async close() {
    await this.flush()
    await this.saveLayout()
    await invoke('set_open', { id: this.id, open: false })
  }

  async remove() {
    if (!notes.delete(this.id)) return
    this.root.remove()
    updateRegion()
    await this.flush()
    clearTimeout(this.layoutTimer)
    this.editor.destroy()
  }
}

/** Cascades new notes down from the top right of the primary monitor. */
function freeSpot(w: number) {
  const s = devicePixelRatio
  const m = areas.monitors[0] ?? { x: 0, y: 0, w: 1200, h: 800 }
  const spot = { x: Math.round(m.x + m.w - (w + 40) * s), y: Math.round(m.y + 40 * s) }
  const step = Math.round(32 * s)
  const taken = () => [...notes.values()].some((n) => Math.abs(n.x - spot.x) < step / 2 && Math.abs(n.y - spot.y) < step / 2)
  for (let i = 0; i < 12 && taken(); i++) {
    spot.x -= step
    spot.y += step
  }
  return spot
}

function show(d: NoteData, focus: boolean): Note {
  let note = notes.get(d.id)
  if (note) {
    note.showReminder(d)
    note.raise()
    note.flash()
  } else {
    note = new Note(d)
    notes.set(d.id, note)
    updateRegion()
    if (d.ringing) note.flash()
  }
  if (focus) {
    note.raise()
    note.editor.commands.focus('end')
  }
  return note
}

async function newNote(bg: string) {
  show(await invoke<NoteData>('create_note', { bg }), true)
}

const WELCOME = `Notes sit on the desktop, **behind** every app.

- [x] Drag the top bar to move, any edge to resize
- [ ] Paste some markdown, it renders as you paste
- [ ] Set a reminder with the bell
- [ ] Type \`# \`, \`- \`, \`1. \`, \`[ ] \` or \`---\` to format

Closing a note keeps it. Delete it from the **notes manager** (the tray icon, or the three lines above).

| Shortcut | Does |
| --- | --- |
| Ctrl+K | Link |
| Ctrl+click | Open link |
`

// ---- Grid ----

let settleTimer = 0

/** Moves several notes at once, gliding, with the grid visible while they do. */
function settle(change: () => void) {
  clearTimeout(settleTimer)
  moving = true
  from = new Map([...notes.values()].map((n) => [n.id, n.area()]))
  desk.classList.add('settling', 'grid')
  change()
  settleTimer = window.setTimeout(() => {
    moving = false
    from.clear()
    desk.classList.remove('settling', 'grid')
    updateRegion()
  }, 900)
}

function setGrid(on: boolean) {
  grid = on
  if (on) settle(() => notes.forEach((n) => { n.align(); n.moveTo({}) }))
}

let before: Map<number, Spot> | null = null

function tidyUp(undo: boolean) {
  if (undo) {
    const old = before
    before = null
    if (old) settle(() => old.forEach((spot, id) => notes.get(id)?.moveTo(spot)))
    return
  }
  before = new Map([...notes.values()].map((n) => [n.id, { x: n.x, y: n.y, w: n.w, h: n.h }]))
  settle(() => {
    const groups = new Map<string, { m: Rect; boxes: Map<Spot, Note> }>()
    for (const n of notes.values()) {
      n.align()
      const { m, box } = n.spot()
      const key = `${m.x},${m.y}`
      const group = groups.get(key) ?? { m, boxes: new Map<Spot, Note>() }
      groups.set(key, group)
      group.boxes.set(box, n)
    }
    const s = devicePixelRatio
    for (const { m, boxes } of groups.values()) {
      for (const [box, to] of tidy([...boxes.keys()], m.w / s, m.h / s)) {
        boxes.get(box)!.moveTo({ x: Math.round(m.x + to.x * s), y: Math.round(m.y + to.y * s) })
      }
    }
  })
}

async function start() {
  const listening = Promise.all([
    listen<{ note: NoteData; focus: boolean }>('note-show', (e) => void show(e.payload.note, e.payload.focus)),
    listen<number>('note-hide', (e) => void notes.get(e.payload)?.remove()),
    listen<Reminder & { id: number }>('note-reminder', (e) => notes.get(e.payload.id)?.showReminder(e.payload)),
    listen<boolean>('grid', (e) => setGrid(e.payload)),
    listen<boolean>('tidy', (e) => tidyUp(e.payload)),
    listen('wallpaper', () => void refreshGlass(areas.origin)),
    listen<Areas>('areas', (e) => {
      areas = e.payload
      void refreshGlass(areas.origin, true)
      lastRegion = ''
      for (const n of notes.values()) n.place()
    }),
    listen<boolean>('flush', async (e) => {
      await Promise.allSettled([...notes.values()].flatMap((n) => [n.flush(), n.saveLayout()]))
      if (!e.payload) return
      // The picture for the next start must show the notes as they are now.
      ;(document.activeElement as HTMLElement | null)?.blur()
      await nextFrame()
      await invoke('take_preview').catch(console.warn)
      await invoke('quit')
    }),
  ])
  const boot = (window as unknown as { __BOOT: Boot }).__BOOT
  if (boot.error) throw new Error(boot.error)
  grid = boot.grid
  areas = boot.areas
  desk.style.setProperty('--cell', `${CELL}px`)
  desk.style.setProperty('--gap', `${GAP}px`)
  // Notes first. Whatever they do not need to appear comes after them.
  restoreGlass()
  for (const n of boot.notes) show(n, false)
  if (boot.firstRun) {
    const note = show({ ...(await invoke<NoteData>('create_note', { bg: 'smoke' })), title: 'Welcome', w: 350, h: 470 }, false)
    insertMarkdown(note.editor, WELCOME)
  }
  await listening
  await nextFrame()
  await new Promise((r) => setTimeout(r))
  performance.mark('notes-shown')
  for (const n of await invoke<NoteData[]>('surface_ready')) if (!notes.has(n.id)) show(n, false)
  await refreshGlass(areas.origin).catch(console.warn)
  previewSoon()
  // A slideshow does not always announce its next picture.
  setInterval(() => void refreshGlass(areas.origin), 60_000)
}

// The browser engine's own shortcuts (reload, print, find) make no sense on a note.
addEventListener('keydown', (e) => {
  const k = e.key.toLowerCase()
  if (['f3', 'f5', 'f7'].includes(k) || (e.ctrlKey && !e.altKey && ['r', 'p', 'f', 'g', 'j', 's', 'o'].includes(k))) {
    e.preventDefault()
  }
}, true)
addEventListener('blur', previewSoon)
addEventListener('contextmenu', (e) => {
  if (!(e.target as HTMLElement).closest('.tiptap, input')) e.preventDefault()
})
// A file dropped beside the text must not replace the page.
addEventListener('dragover', (e) => e.preventDefault())
addEventListener('drop', (e) => e.preventDefault())

void start()
