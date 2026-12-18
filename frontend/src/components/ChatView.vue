<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { state, sendMessage, stopGeneration, regenerate, showToast, openConfig } from '../store/ai'
import type { Message } from '../lib/ai'
import { copyText } from '../lib/clipboard'
import { formatClock, formatDayLabel } from '../lib/format'
import Icon from './Icon.vue'
import MarkdownBody from './MarkdownBody.vue'
import ChatErrorAlert from './ChatErrorAlert.vue'

interface MessageRow {
  key: string
  msg: Message
  index: number
  isLastMessage: boolean
}
type Row = { kind: 'day'; key: string; label: string } | { kind: 'message'; key: string; data: MessageRow }

const messages = computed(() => state.session?.messages ?? [])
const lastAssistantIndex = computed(() => {
  for (let index = messages.value.length - 1; index >= 0; index -= 1) {
    if (messages.value[index].role === 'assistant') return index
  }
  return -1
})
const lastMessage = computed(() => messages.value[messages.value.length - 1] ?? null)
const inlineErrorIndex = computed(() =>
  state.chatErrorKind === 'generate' && lastMessage.value?.role === 'assistant' ? lastAssistantIndex.value : -1,
)
const standaloneError = computed(() => state.chatError !== null && inlineErrorIndex.value < 0)

const rows = computed<Row[]>(() => {
  const out: Row[] = []
  let previousDay = ''
  const list = messages.value
  for (let index = 0; index < list.length; index += 1) {
    const msg = list[index]
    const day = formatDayLabel(msg.created_at)
    if (day !== previousDay) {
      previousDay = day
      out.push({ kind: 'day', key: 'day-' + index + '-' + day, label: day })
    }
    out.push({
      kind: 'message',
      key: 'msg-' + index,
      data: { key: 'msg-' + index, msg, index, isLastMessage: index === list.length - 1 },
    })
  }
  return out
})

const composerFocused = ref(false)
const textarea = ref<HTMLTextAreaElement | null>(null)
const scroller = ref<HTMLElement | null>(null)
let stickToBottom = true

const canSend = computed(
  () =>
    state.draft.trim().length > 0 &&
    !state.sendPending &&
    !state.regeneratePending &&
    state.activeSessionId === null,
)
const canStop = computed(
  () =>
    state.activeSessionId !== null && (state.activeState === 'streaming' || state.activeState === 'stopping'),
)

function submit(): void {
  if (!canSend.value) return
  sendMessage(state.draft)
}

function showRegenerate(data: MessageRow): boolean {
  return (
    data.isLastMessage &&
    data.msg.role === 'assistant' &&
    state.activeSessionId === null &&
    !state.regeneratePending &&
    !state.sendPending
  )
}

async function copyMessage(message: Message): Promise<void> {
  if (!message.content) return
  if (await copyText(message.content)) showToast('success', '已复制到剪贴板')
  else showToast('danger', '复制失败，请手动选择文本')
}

function adjustHeight(): void {
  const el = textarea.value
  if (!el) return
  el.style.height = 'auto'
  const next = Math.min(el.scrollHeight, 132)
  el.style.height = Math.max(next, 22) + 'px'
}

function focusTextarea(): void {
  const el = textarea.value
  if (!el) return
  el.focus()
  const end = el.value.length
  el.setSelectionRange(end, end)
}

function onTextareaKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Enter' || event.shiftKey || event.isComposing) return
  event.preventDefault()
  if (canSend.value) submit()
}

function onScroll(): void {
  const el = scroller.value
  if (!el) return
  stickToBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 80
}

function scrollToBottom(force = false): void {
  const el = scroller.value
  if (!el) return
  if (force || stickToBottom) el.scrollTop = el.scrollHeight
}

watch(
  () => messages.value.length,
  () => {
    stickToBottom = true
    void nextTick(() => scrollToBottom(true))
  },
)
watch(
  () => (lastMessage.value ? lastMessage.value.content.length : 0),
  () => {
    void nextTick(() => scrollToBottom())
  },
)
watch(
  () => state.session?.id ?? '',
  () => {
    stickToBottom = true
    void nextTick(() => scrollToBottom(true))
  },
)
watch(
  () => state.draft,
  () => {
    void nextTick(adjustHeight)
  },
)
watch(
  () => state.focusSeq,
  () => {
    void nextTick(focusTextarea)
  },
)

onMounted(() => {
  adjustHeight()
  void nextTick(() => {
    scrollToBottom(true)
    focusTextarea()
  })
})
</script>

<template>
  <div v-if="messages.length === 0" class="empty-screen">
    <div class="empty-hero">
      <div class="empty-kicker">新会话</div>
      <h1 class="empty-title">把问题<br />写在这里。</h1>
      <p class="empty-sub">可以是一句话，也可以是一段还没整理好的文字。</p>
    </div>
    <div class="empty-spacer"></div>
  </div>
  <div v-else ref="scroller" class="messages chat-messages" @scroll="onScroll">
    <template v-for="row in rows" :key="row.key">
      <div v-if="row.kind === 'day'" class="day-divider">{{ row.label }}</div>
      <div v-else-if="row.data.msg.role === 'user'" class="msg-user">
        <span class="msg-role">你</span>
        <span>{{ row.data.msg.content }}</span>
      </div>
      <div v-else class="msg-ai">
        <div class="msg-role-row">
          <span class="mark sm" aria-hidden="true"><Icon name="mark" /></span>
          <span class="msg-role">FloatLite</span>
          <span class="msg-time">{{ formatClock(row.data.msg.created_at) }}</span>
        </div>
        <MarkdownBody :content="row.data.msg.content" :streaming="row.data.msg.status === 'streaming'" />
        <ChatErrorAlert v-if="inlineErrorIndex === row.data.index" />
        <div class="msg-actions">
          <button
            v-if="row.data.msg.content"
            class="link-btn"
            type="button"
            @click="copyMessage(row.data.msg)"
          >
            <Icon name="copy" />复制
          </button>
          <button
            v-if="showRegenerate(row.data)"
            class="link-btn muted"
            type="button"
            @click="regenerate"
          >
            <Icon name="refresh" />重新生成
          </button>
        </div>
      </div>
    </template>
  </div>

  <div class="composer-dock" :class="{ 'empty-composer': messages.length === 0 }">
    <div v-if="standaloneError" class="chat-error-dock"><ChatErrorAlert /></div>
    <div v-else-if="state.synced && !state.configured" class="alert" role="status">
      <span class="alert-icon"><Icon name="alert" /></span>
      <div class="alert-main">
        <b>尚未配置 AI</b>
        <span>填好接口地址、模型与密钥后即可开始对话。</span>
      </div>
      <button class="link-btn" type="button" @click="openConfig()">去配置</button>
    </div>
    <div class="composer" :class="{ 'is-focus': composerFocused }" role="group" aria-label="输入区">
      <textarea
        ref="textarea"
        v-model="state.draft"
        class="composer-input"
        rows="1"
        :placeholder="state.activeSessionId !== null ? '回答中，可以先补充上下文…' : '问点什么，或者粘贴一段文字…'"
        aria-label="输入消息"
        @focus="composerFocused = true"
        @blur="composerFocused = false"
        @input="adjustHeight"
        @keydown="onTextareaKeydown"
      ></textarea>
      <div class="composer-bar">
        <div class="composer-tools">
          <button
            class="plus-btn"
            type="button"
            disabled
            title="文件与截图提问将在后续版本提供"
            aria-label="添加内容（后续版本提供）"
          >
            <Icon name="plus" />
          </button>
        </div>
        <button
          v-if="canStop"
          class="send-btn stop"
          type="button"
          aria-label="停止生成"
          title="停止生成"
          :disabled="state.activeState === 'stopping'"
          @click="stopGeneration"
        >
          <Icon name="stop" />
        </button>
        <button
          v-else
          class="send-btn"
          type="button"
          aria-label="发送"
          title="发送"
          :disabled="!canSend"
          @click="submit"
        >
          <Icon name="send" />
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.chat-messages {
  overflow-y: auto;
  padding: 16px 16px 6px;
  overscroll-behavior: contain;
}
.chat-messages::-webkit-scrollbar { width: 6px; }
.chat-messages::-webkit-scrollbar-thumb { background: var(--surface-3); border-radius: 99px; }
.msg-ai .msg-role {
  font-family: var(--font-display);
  font-size: var(--fs-md);
  letter-spacing: var(--ls-normal);
}
.msg-user > span:last-child {
  min-width: 0;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.msg-ai .alert { margin: 10px 0 0; }
.chat-error-dock :deep(.alert) { margin-bottom: 10px; }
.chat-code :deep(pre) { padding-bottom: 11px; }
.chat-code :deep(.icon-btn) { color: var(--code-muted); }
</style>
