<script setup lang="ts">
import { computed } from 'vue'
import { renderMarkdown } from '../lib/markdown'
import { copyText } from '../lib/clipboard'
import { sendCommand } from '../lib/ai'
import type { Source } from '../lib/ai'
import { showToast } from '../store/ai'

const props = defineProps<{ content: string; streaming?: boolean; sources?: Source[] | null }>()
const html = computed(
  () =>
    renderMarkdown(props.content, props.sources ?? undefined) +
    (props.streaming && /\S/.test(props.content) ? '<span class="caret" aria-hidden="true"></span>' : ''),
)

async function copyCode(button: HTMLElement): Promise<void> {
  const block = button.closest('.codeblock')
  const pre = block?.querySelector('pre')
  const text = pre?.textContent ?? ''
  if (!text) return
  if (await copyText(text)) showToast('success', '已复制到剪贴板')
  else showToast('danger', '复制失败，请手动选择文本')
}

/** 打开链接：Rust 侧只放行 http/https，其余 scheme 已被渲染层标为 is-blocked。 */
function openLink(link: HTMLElement): void {
  if (link.classList.contains('is-blocked')) {
    showToast('warn', '不支持的链接类型，未打开')
    return
  }
  const url = link.getAttribute('data-url') ?? ''
  if (!url) return
  if (!sendCommand({ cmd: 'open_url', url })) {
    showToast('danger', '无法打开链接，请手动复制')
  }
}

async function copyLink(link: HTMLElement): Promise<void> {
  if (link.classList.contains('is-blocked')) {
    showToast('warn', '不支持的链接类型，未复制')
    return
  }
  const url = link.getAttribute('data-url') ?? ''
  if (!url) return
  if (await copyText(url)) showToast('success', '已复制链接')
  else showToast('danger', '复制失败，请手动选择链接')
}

function findLink(target: HTMLElement): HTMLElement | null {
  return target.closest<HTMLElement>('.md-link, .md-cite')
}

function onClick(event: MouseEvent): void {
  const target = event.target as HTMLElement | null
  if (!target) return
  const codeButton = target.closest<HTMLElement>('.code-copy')
  if (codeButton) {
    event.preventDefault()
    void copyCode(codeButton)
    return
  }
  const link = findLink(target)
  if (link) {
    event.preventDefault()
    // 左键用系统浏览器打开；按住 Shift 或右键菜单仍可复制。
    if (event.shiftKey) void copyLink(link)
    else openLink(link)
  }
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Enter' && event.key !== ' ') return
  const target = event.target as HTMLElement | null
  if (!target) return
  const link = findLink(target)
  if (!link) return
  event.preventDefault()
  if (event.key === ' ') void copyLink(link)
  else openLink(link)
}
</script>

<template>
  <div class="msg-body" v-html="html" @click="onClick" @keydown="onKeydown"></div>
</template>
