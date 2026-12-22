import type { Editor } from '@tiptap/core'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createEditor, insertMarkdown, isRichHtml, LIMIT } from '../src/editor'

let editor: Editor
const onLimit = vi.fn()
const make = () => {
  onLimit.mockClear()
  const el = document.createElement('div')
  document.body.append(el)
  editor = createEditor(el, null, {
    onChange() {}, onState() {}, onLimit, onLink() {}, storeImages: async () => [],
  })
  return editor
}
afterEach(() => editor.destroy())

function paste(text: string, html = '') {
  const event = new Event('paste', { cancelable: true, bubbles: true })
  Object.assign(event, {
    clipboardData: {
      files: [], types: html ? ['text/plain', 'text/html'] : ['text/plain'],
      getData: (t: string) => (t === 'text/plain' ? text : t === 'text/html' ? html : ''),
    },
  })
  editor.view.dom.dispatchEvent(event)
}

const FULL = `# Heading

Some **bold**, *italic*, <u>under</u>, ~~gone~~ and [a link](https://example.com).

- one
- two
  - nested

1. first
2. second

- [ ] todo
- [x] done

---

| A | B |
| --- | --- |
| 1 | **2** |

![pic](https://example.com/a.png)

> quote

\`\`\`js
let x = 1
\`\`\``

describe('pasting markdown', () => {
  it('renders every supported element', () => {
    make()
    paste(FULL)
    const html = editor.getHTML()
    for (const part of [
      '<h1>Heading</h1>', '<strong>bold</strong>', '<em>italic</em>', '<u>under</u>', '<s>gone</s>',
      'href="https://example.com"', '<ul', '<ol', 'data-type="taskList"', 'data-checked="true"', '<hr>',
      '<table', '<th', '<img src="https://example.com/a.png"', '<blockquote>', 'let x = 1',
    ]) expect(html).toContain(part)
    expect(html).not.toContain('**')
    editor.state.doc.check()
  })

  it('leaves no blank paragraph in front', () => {
    make()
    paste('# Title\n\ntext')
    expect(editor.getJSON().content![0].type).toBe('heading')
  })

  it('round-trips through markdown', () => {
    make()
    paste(FULL)
    const once = editor.getJSON()
    const md = editor.getMarkdown()
    editor.destroy()
    make()
    insertMarkdown(editor, md)
    expect(editor.getJSON()).toEqual(once)
  })

  it('joins one line into the sentence being typed', () => {
    make()
    editor.commands.setContent({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'say ' }] }] })
    editor.commands.focus('end')
    paste('**hi**')
    expect(editor.getHTML()).toBe('<p>say <strong>hi</strong></p>')
  })

  it('keeps single line breaks of plain text', () => {
    make()
    paste('milk\r\neggs')
    expect(editor.getHTML()).toMatch(/milk<br>eggs/)
  })

  it('reads markdown copied from a code editor, and HTML copied from a page', () => {
    make()
    paste('# From VS Code', '<div style="color:#000"><span># From VS Code</span></div>')
    expect(editor.getHTML()).toContain('<h1>From VS Code</h1>')
    expect(isRichHtml('<p>a <strong>b</strong></p>')).toBe(true)
    expect(isRichHtml('<div><span>x</span><br></div>')).toBe(false)
  })

  it('stays literal inside a code block', () => {
    make()
    editor.commands.setContent('<pre><code>x</code></pre>')
    editor.commands.setTextSelection(2)
    paste('**no**')
    expect(editor.getText()).toContain('**no**')
  })

  it('does not run scripts or keep script links', () => {
    make()
    paste('[x](javascript:alert(1)) <img src=x onerror=alert(1)> <script>alert(1)</script>')
    expect(editor.getHTML()).not.toMatch(/href="javascript|onerror=|<script/)
  })
})

describe('text limit', () => {
  it('cuts a paste that is too long and says so', () => {
    make()
    paste('a'.repeat(LIMIT + 50))
    expect(editor.state.doc.textContent.length).toBe(LIMIT)
    expect(onLimit).toHaveBeenCalled()
  })
  it('blocks typing at the limit but allows deleting', () => {
    make()
    paste('a'.repeat(LIMIT))
    editor.commands.insertContent('b')
    expect(editor.state.doc.textContent.length).toBe(LIMIT)
    editor.commands.deleteRange({ from: 1, to: 11 })
    expect(editor.state.doc.textContent.length).toBe(LIMIT - 10)
  })
})
