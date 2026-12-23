import MarkdownIt, { type StateInline } from 'markdown-it'
import type { Source } from './ai'

const COPY_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/></svg>'

const md = new MarkdownIt({
  html: false,
  linkify: true,
  breaks: true,
  typographer: false,
})

md.renderer.rules.link_open = (tokens, idx) => {
  const rawHref = tokens[idx].attrGet('href')
  const href = typeof rawHref === 'string' ? rawHref : ''
  const escaped = md.utils.escapeHtml(href)
  if (/^https?:\/\//i.test(href)) {
    return (
      '<span class="md-link" role="link" tabindex="0" data-url="' +
      escaped +
      '" title="点击用浏览器打开，Shift+点击复制链接">'
    )
  }
  return '<span class="md-link is-blocked" title="不支持的链接类型">'
}

md.renderer.rules.link_close = () => '</span>'

md.renderer.rules.image = (tokens, idx) => {
  const alt = md.utils.escapeHtml(tokens[idx].content || '')
  return (
    '<span class="md-image-ref" title="不加载远程图片">[图片' +
    (alt ? '：' + alt : '') +
    ']</span>'
  )
}

md.renderer.rules.fence = (tokens, idx) => {
  const token = tokens[idx]
  const info = token.info.trim().split(/\s+/)[0] ?? ''
  const language = info ? md.utils.escapeHtml(info.slice(0, 24)) : '代码'
  const code = md.utils.escapeHtml(token.content)
  return (
    '<div class="codeblock chat-code"><div class="code-head">' +
    '<span class="code-lang">' + language + '</span>' +
    '<button class="icon-btn xs code-copy" type="button" aria-label="复制代码" title="复制代码">' +
    COPY_ICON +
    '</button></div><pre>' +
    code +
    '</pre></div>'
  )
}

const MAX_CITE_TITLE_CHARS = 14

/** 行内来源引用：[n] 且正文 sources 中有对应条目时，渲染成可点击的标题小标签。 */
md.inline.ruler.before('text', 'citation', (state: StateInline, silent: boolean) => {
  const src = state.src
  const start = state.pos
  if (state.linkLevel > 0) return false
  if (src.charCodeAt(start) !== 0x5b) return false
  let end = start + 1
  while (end < src.length && src.charCodeAt(end) >= 0x30 && src.charCodeAt(end) <= 0x39) end += 1
  if (end === start + 1 || src.charCodeAt(end) !== 0x5d) return false
  const next = src.charCodeAt(end + 1)
  // 紧跟 ( 或 [ 的是 Markdown 链接，不当作引用。
  if (next === 0x28 || next === 0x5b) return false
  const env = state.env as { sources?: Source[] }
  const sources = env.sources ?? []
  const index = Number(src.slice(start + 1, end))
  if (!Number.isSafeInteger(index) || index < 1 || index > sources.length) return false
  const source = sources[index - 1]
  if (!source || typeof source.url !== 'string' || !/^https?:\/\//i.test(source.url)) return false
  if (!silent) {
    const rawTitle = typeof source.title === 'string' ? source.title.trim() : ''
    const title = rawTitle || source.url
    const chars = Array.from(title)
    const label =
      chars.length > MAX_CITE_TITLE_CHARS
        ? chars.slice(0, MAX_CITE_TITLE_CHARS).join('') + '…'
        : title
    const snippet = typeof source.snippet === 'string' ? source.snippet.trim() : ''
    const tooltip = [title, snippet, source.url].filter(Boolean).join('\n')
    const token = state.push('html_inline', '', 0)
    token.content =
      '<span class="md-cite" role="link" tabindex="0" data-url="' +
      md.utils.escapeHtml(source.url) +
      '" title="' +
      md.utils.escapeHtml(tooltip).replace(/\n/g, '&#10;') +
      '">' +
      md.utils.escapeHtml(label) +
      '</span>'
  }
  state.pos = end + 1
  return true
})

export function renderMarkdown(text: string, sources?: Source[]): string {
  if (!text) return ''
  return md.render(text, { sources: sources ?? [] })
}
