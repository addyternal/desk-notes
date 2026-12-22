import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { glass, when, whenShort } from './themes'

interface Summary { id: number; title: string; snippet: string; bg: string; open: boolean; updatedAt: number; remindAt: number | null }

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T
const search = $<HTMLInputElement>('search')
const list = $('list')
const status = $('status')
const autostart = $<HTMLInputElement>('autostart')
let trash = false
let request = 0

const run = (cmd: string, args?: Record<string, unknown>) =>
  invoke(cmd, args).finally(() => status.classList.remove('ok')).then(
    () => (status.textContent = ''),
    (e) => (status.textContent = String(e)),
  )

function button(text: string, act: () => void, cls = '') {
  const b = document.createElement('button')
  b.textContent = text
  b.className = cls
  b.onclick = act
  return b
}

function row(n: Summary) {
  const r = document.createElement('article')
  r.className = 'row'
  const chip = document.createElement('span')
  chip.className = 'chip'
  chip.style.background = glass(n.bg).chip
  const info = document.createElement('div')
  info.className = 'info'
  const title = document.createElement('strong')
  title.textContent = n.title.trim() || 'Untitled'
  const snippet = document.createElement('p')
  snippet.textContent = n.snippet.replace(/\s+/g, ' ').trim() || 'Empty note'
  const time = document.createElement('time')
  time.textContent = `Updated ${when(n.updatedAt)}` + (n.remindAt ? ` · Reminder ${whenShort(n.remindAt)}` : '')
  info.append(title, snippet, time)
  r.append(chip, info)
  const { id } = n
  if (trash) {
    const purge = button('Delete forever', () => {
      if (purge.dataset.sure) return void run('purge_note', { id })
      purge.dataset.sure = '1'
      purge.textContent = 'Click again to confirm'
      setTimeout(() => {
        delete purge.dataset.sure
        purge.textContent = 'Delete forever'
      }, 3000)
    }, 'danger')
    r.append(button('Restore', () => void run('restore_note', { id })), purge)
  } else {
    r.append(
      button(n.open ? 'Close' : 'Open', () => void run('set_open', { id, open: !n.open })),
      button('Delete', () => void run('trash_note', { id }), 'danger'),
    )
  }
  return r
}

async function refresh() {
  const mine = ++request
  const query = search.value
  const notes = await invoke<Summary[]>('list_notes', { query, trash })
  if (mine !== request) return
  if (notes.length) return list.replaceChildren(...notes.map(row))
  const empty = document.createElement('p')
  empty.className = 'empty'
  empty.textContent = query.trim() ? 'No notes match your search.' : trash ? 'Trash is empty.' : 'No notes yet.'
  list.replaceChildren(empty)
}

function showTab(t: boolean) {
  trash = t
  $('tab-notes').setAttribute('aria-pressed', String(!t))
  $('tab-trash').setAttribute('aria-pressed', String(t))
  void refresh()
}

search.oninput = () => void refresh()
$('new').onclick = () => void run('new_note')
$('tab-notes').onclick = () => showTab(false)
$('tab-trash').onclick = () => showTab(true)
$('export').onclick = async () => {
  const d = new Date()
  const two = (n: number) => String(n).padStart(2, '0')
  const folder = `Desk Notes ${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}${two(d.getMinutes())}${two(d.getSeconds())}`
  status.classList.remove('ok')
  try {
    const count = await invoke<number | null>('export_notes', { folder })
    if (count === null) return
    status.classList.add('ok')
    status.textContent = `Exported ${count} ${count === 1 ? 'note' : 'notes'}`
  } catch (e) {
    status.textContent = `Export failed: ${e}`
  }
}
$('folder').onclick = () => void run('open_data_folder')
autostart.onchange = async () => {
  try {
    autostart.checked = await invoke<boolean>('set_autostart', { on: autostart.checked })
  } catch (e) {
    autostart.checked = !autostart.checked
    status.textContent = String(e)
  }
}
const grid = $<HTMLInputElement>('grid')
grid.onchange = () => void run('set_grid', { on: grid.checked })
const tidy = $<HTMLButtonElement>('tidy')
let undoTimer = 0
function offerUndo(on: boolean) {
  clearTimeout(undoTimer)
  tidy.textContent = on ? 'Undo tidy up' : 'Tidy up'
  if (on) undoTimer = window.setTimeout(() => offerUndo(false), 15_000)
}
tidy.onclick = () => {
  const undo = tidy.textContent !== 'Tidy up'
  void run('tidy_notes', { undo })
  offerUndo(!undo)
}
const readGrid = async () => (grid.checked = await invoke<boolean>('get_grid'))
const readAutostart = async () => (autostart.checked = await invoke<boolean>('get_autostart'))
// Task Manager can change it while this window is in the background.
addEventListener('focus', () => void readAutostart())
addEventListener('contextmenu', (e) => e.target !== search && e.preventDefault())

await listen('notes-changed', () => void refresh())
await listen<boolean>('grid', (e) => (grid.checked = e.payload))
await listen('manager-show', async () => {
  search.value = ''
  await Promise.allSettled([refresh(), readAutostart()])
  await invoke('manager_reveal')
  search.focus()
})
await Promise.allSettled([refresh(), readAutostart(), readGrid()])
await invoke('manager_loaded')
