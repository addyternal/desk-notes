import { Editor, Extension, type JSONContent } from '@tiptap/core'
import { Image } from '@tiptap/extension-image'
import { TaskItem, TaskList } from '@tiptap/extension-list'
import { TableKit } from '@tiptap/extension-table'
import { Placeholder } from '@tiptap/extensions'
import { Markdown } from '@tiptap/markdown'
import { Plugin } from '@tiptap/pm/state'
import StarterKit from '@tiptap/starter-kit'

export const LIMIT = 10_000

export interface Hooks {
  onChange(): void
  onState(): void
  onLimit(): void
  onLink(url: string): void
  /** Stores image files and resolves to the addresses to show them from. */
  storeImages(files: File[]): Promise<string[]>
}

/** Rejects any edit that would take a note past the limit. Deleting always works. */
const TextLimit = (onLimit: () => void) =>
  Extension.create({
    name: 'textLimit',
    addProseMirrorPlugins: () => [
      new Plugin({
        filterTransaction(tr, state) {
          if (!tr.docChanged) return true
          const size = tr.doc.textContent.length
          if (size <= LIMIT || size <= state.doc.textContent.length) return true
          onLimit()
          return false
        },
      }),
    ],
  })

/** Whether copied HTML carries formatting of its own. Code editors only send styled spans. */
export const isRichHtml = (html: string) =>
  /<(h[1-6]|strong|b|em|i|u|s|ul|ol|table|blockquote|img|hr|a\s[^>]*href)[\s>/]/i.test(html)

const isUrl = (text: string) => /^https?:\/\/\S+$/i.test(text.trim())

const pickImages = (data: DataTransfer | null) =>
  Array.from(data?.files ?? []).filter((f) => f.type.startsWith('image/'))

export function createEditor(element: HTMLElement | null, content: JSONContent | null, hooks: Hooks): Editor {
  const editor: Editor = new Editor({
    element,
    extensions: [
      StarterKit.configure({ link: { openOnClick: false, defaultProtocol: 'https' } }),
      TaskList,
      TaskItem.configure({ nested: true }),
      TableKit.configure({ table: { resizable: false } }),
      Image.configure({ inline: true, allowBase64: true }),
      Placeholder.configure({ placeholder: 'Write or paste markdown…' }),
      // `breaks` keeps single line breaks, so plain multi-line text pastes as it looks.
      Markdown.configure({ markedOptions: { gfm: true, breaks: true } }),
      TextLimit(hooks.onLimit),
    ],
    content,
    onUpdate: hooks.onChange,
    onTransaction: hooks.onState,
    editorProps: {
      handlePaste: (_view, event) => paste(editor, event, hooks),
      handleDrop: (view, event) => {
        const files = pickImages(event.dataTransfer)
        if (!files.length) return false
        event.preventDefault()
        const at = view.posAtCoords({ left: event.clientX, top: event.clientY })
        void insertImages(editor, files, hooks, at?.pos)
        return true
      },
      handleDOMEvents: {
        click: (_view, event) => {
          const link = (event.target as HTMLElement).closest('a')
          if (!link) return false
          event.preventDefault()
          if (event.ctrlKey) hooks.onLink(link.href)
          return false
        },
      },
    },
  })
  return editor
}

export async function insertImages(editor: Editor, files: File[], hooks: Hooks, pos?: number) {
  const urls = await hooks.storeImages(files)
  if (!urls.length || editor.isDestroyed) return
  const nodes = urls.map((src) => ({ type: 'image', attrs: { src } }))
  const at = Math.min(pos ?? editor.state.selection.to, editor.state.doc.content.size)
  editor.chain().focus().insertContentAt(at, nodes).run()
}

function paste(editor: Editor, event: ClipboardEvent, hooks: Hooks): boolean {
  const data = event.clipboardData
  if (!data) return false
  const text = data.getData('text/plain')
  const files = pickImages(data)
  if (files.length && !text) {
    void insertImages(editor, files, hooks)
    return true
  }
  if (!text) return false
  const { selection, doc } = editor.state
  const selected = doc.textBetween(selection.from, selection.to).length
  const room = LIMIT - doc.textContent.length + selected
  const fits = text.length <= room

  if (fits) {
    // Code blocks take text literally, and a URL over a selection becomes its link.
    if (editor.isActive('codeBlock') || (!selection.empty && isUrl(text))) return false
    if (isRichHtml(data.getData('text/html'))) return false
  } else {
    hooks.onLimit()
    if (room <= 0) return true
  }
  const part = text.slice(0, room)
  if (editor.isActive('codeBlock')) editor.view.dispatch(editor.state.tr.insertText(part))
  else insertMarkdown(editor, part)
  return true
}

export function insertMarkdown(editor: Editor, markdown: string) {
  const blocks = editor.markdown!.parse(markdown.replace(/\r\n?/g, '\n')).content ?? []
  // One paragraph joins the line being typed instead of starting a new one.
  const inline = blocks.length === 1 && blocks[0].type === 'paragraph'
  const content = inline ? (blocks[0].content ?? []) : blocks
  const { $from, empty } = editor.state.selection
  // Blocks pasted on a blank line replace it, so no empty line is left above them.
  const blank = !inline && empty && $from.parent.type.name === 'paragraph' && !$from.parent.content.size
  const at = blank ? { from: $from.before(), to: $from.after() } : editor.state.selection
  editor.chain().insertContentAt({ from: at.from, to: at.to }, content).scrollIntoView().run()
}
