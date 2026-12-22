import MarkdownIt from 'markdown-it'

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

export function renderMarkdown(text: string): string {
  if (!text) return ''
  return md.render(text)
}
