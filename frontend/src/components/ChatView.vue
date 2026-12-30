<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  state,
  sendMessage,
  stopGeneration,
  regenerate,
  showToast,
  openConfig,
  requestUpload,
  requestCapture,
  requestShareScreen,
  clearAttachment,
  sendExplainImage,
  saveMessageImage,
  openMessageImagePreview,
  openPendingImagePreview,
  toggleWebSearch,
} from '../store/ai'
import type { Message, Source } from '../lib/ai'
import { copyText } from '../lib/clipboard'
import { computeContextStats, formatTokenCount } from '../lib/context'
import { formatClock, formatDayLabel } from '../lib/format'
import Icon from './Icon.vue'
import MarkdownBody from './MarkdownBody.vue'
import ChatErrorAlert from './ChatErrorAlert.vue'
import SearchActivity from './SearchActivity.vue'
import ToolActivity from './ToolActivity.vue'

type SearchPhase = 'searching' | 'supplementing' | 'reading' | 'done' | 'failed'
interface SearchActivityModel {
  phase: SearchPhase
  hits: number
  sources: Source[]
  streaming: boolean
  hasContent: boolean
}
interface MessageRow {
  key: string
  msg: Message
  index: number
  isLastMessage: boolean
  searchActivity: SearchActivityModel | null
  answerPending: boolean
}
type Row = { kind: 'day'; key: string; label: string } | { kind: 'message'; key: string; data: MessageRow }

const messages = computed(() => state.session?.messages ?? [])
const hasMessages = computed(() => messages.value.length > 0)
const contextStats = computed(() => {
  const usage =
    state.session && state.contextUsageSessionId === state.session.id ? state.contextUsage : null
  const searchTokens =
    state.session && state.searchStatus?.sessionId === state.session.id
      ? state.searchStatus.injectionTokens
      : 0
  return computeContextStats(messages.value, state.draft, state.contextLimit, usage, searchTokens)
})
const contextLabel = computed(() => {
  const stats = contextStats.value
  const prefix = stats.estimated ? '≈' : ''
  return `${prefix}${formatTokenCount(stats.totalTokens)} tokens`
})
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

function hasVisibleText(text: string): boolean {
  return /\S/.test(text)
}

const TRANSLATE_PROMPT = '翻译一下：'

function insertTranslatePrompt(): void {
  if (composerBusy.value) return
  if (!state.draft.includes(TRANSLATE_PROMPT)) state.draft = TRANSLATE_PROMPT + state.draft
  void nextTick(focusTextarea)
}

const rows = computed<Row[]>(() => {
  const out: Row[] = []
  let previousDay = ''
  const list = messages.value
  const session = state.session
  const sessionKey = session?.id ?? ''
  const live = state.searchStatus && session && state.searchStatus.sessionId === session.id ? state.searchStatus : null
  for (let index = 0; index < list.length; index += 1) {
    const msg = list[index]
    const day = formatDayLabel(msg.created_at)
    if (day !== previousDay) {
      previousDay = day
      out.push({ kind: 'day', key: 'day-' + sessionKey + '-' + index + '-' + day, label: day })
    }
    let searchActivity: MessageRow['searchActivity'] = null
    if (msg.role === 'assistant') {
      if (index === lastAssistantIndex.value && live && msg.status !== 'interrupted') {
        const sources = live.sources.length > 0 ? live.sources : (msg.sources ?? [])
        searchActivity = {
          phase: live.phase,
          hits: live.hits || sources.length,
          sources,
          streaming: msg.status === 'streaming',
          hasContent: hasVisibleText(msg.content),
        }
      } else if (msg.sources && msg.sources.length > 0) {
        searchActivity = {
          phase: 'done',
          hits: msg.sources.length,
          sources: msg.sources,
          streaming: false,
          hasContent: hasVisibleText(msg.content),
        }
      }
    }
    const answerPending =
      msg.role === 'assistant' &&
      !searchActivity &&
      msg.status === 'streaming' &&
      !hasVisibleText(msg.content)
    out.push({
      kind: 'message',
      key: 'msg-' + sessionKey + '-' + index + '-' + msg.created_at,
      data: {
        key: 'msg-' + sessionKey + '-' + index + '-' + msg.created_at,
        msg,
        index,
        isLastMessage: index === list.length - 1,
        searchActivity,
        answerPending,
      },
    })
  }
  return out
})

const composerFocused = ref(false)
const textarea = ref<HTMLTextAreaElement | null>(null)
const scroller = ref<HTMLElement | null>(null)
const plusMenuRef = ref<HTMLElement | null>(null)
const plusMenuOpen = ref(false)
let stickToBottom = true

const composerBusy = computed(
  () => state.sendPending || state.regeneratePending || state.activeSessionId !== null,
)
const canSend = computed(
  () =>
    (state.draft.trim().length > 0 || state.pendingImage !== null) &&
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

function closePlusMenu(): void {
  plusMenuOpen.value = false
}

function togglePlusMenu(): void {
  if (composerBusy.value) return
  plusMenuOpen.value = !plusMenuOpen.value
}

function chooseUpload(): void {
  closePlusMenu()
  requestUpload()
}

function chooseCapture(): void {
  closePlusMenu()
  requestCapture()
}

function chooseShareScreen(): void {
  closePlusMenu()
  requestShareScreen()
}

function onDocumentPointerDown(event: PointerEvent): void {
  if (!plusMenuOpen.value) return
  const root = plusMenuRef.value
  const target = event.target as Node | null
  if (root && target && root.contains(target)) return
  closePlusMenu()
}

function onMenuKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape' || !plusMenuOpen.value) return
  event.preventDefault()
  event.stopPropagation()
  closePlusMenu()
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
  () =>
    lastMessage.value
      ? lastMessage.value.content.length + ':' + (lastMessage.value.tools?.length ?? 0)
      : '0',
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
watch(composerBusy, (busy) => {
  if (busy) closePlusMenu()
})

onMounted(() => {
  document.addEventListener('pointerdown', onDocumentPointerDown)
  window.addEventListener('keydown', onMenuKeydown, true)
  adjustHeight()
  void nextTick(() => {
    scrollToBottom(true)
    focusTextarea()
  })
})

onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onDocumentPointerDown)
  window.removeEventListener('keydown', onMenuKeydown, true)
})
</script>

<template>
  <div v-if="messages.length === 0" class="empty-screen">
    <div class="empty-hero">
      <div class="empty-kicker">新会话</div>
      <h1 class="empty-title">把问题<br />写在这里。</h1>
      <p class="empty-sub">可以是一句话，也可以是一段还没整理好的文字。</p>
      <button
        class="chip empty-chip"
        type="button"
        :disabled="composerBusy"
        title="把「翻译一下：」填入输入框"
        @click="insertTranslatePrompt"
      >
        翻译一下
      </button>
    </div>
    <div class="empty-spacer"></div>
  </div>
  <template v-else>
  <div ref="scroller" class="messages chat-messages" @scroll="onScroll">
    <template v-for="row in rows" :key="row.key">
      <div v-if="row.kind === 'day'" class="day-divider">{{ row.label }}</div>
      <div v-else-if="row.data.msg.role === 'user'" class="msg-user">
        <div class="msg-user-body">
          <div v-if="row.data.msg.image" class="msg-user-image">
            <button
              class="msg-image-btn"
              type="button"
              title="预览原图"
              aria-label="预览原图"
              @click="openMessageImagePreview(state.session?.id ?? '', row.data.index)"
            >
              <img class="msg-image" :src="row.data.msg.image.thumbnail" alt="图片消息" />
            </button>
            <button
              class="link-btn muted msg-image-save"
              type="button"
              @click="saveMessageImage(state.session?.id ?? '', row.data.index)"
            >
              保存图片
            </button>
          </div>
          <span v-if="row.data.msg.content" class="msg-user-text">{{ row.data.msg.content }}</span>
        </div>
      </div>
      <div v-else class="msg-ai">
        <SearchActivity
          v-if="row.data.searchActivity"
          :phase="row.data.searchActivity.phase"
          :hits="row.data.searchActivity.hits"
          :sources="row.data.searchActivity.sources"
          :streaming="row.data.searchActivity.streaming"
          :has-content="row.data.searchActivity.hasContent"
        />
        <ToolActivity
          v-if="row.data.msg.tools && row.data.msg.tools.length > 0"
          :traces="row.data.msg.tools"
          :streaming="row.data.msg.status === 'streaming'"
          :has-content="hasVisibleText(row.data.msg.content)"
        />
        <div v-else-if="row.data.answerPending" class="answer-pending" role="status" aria-live="polite">
          <span class="answer-pending-dot" aria-hidden="true"></span>
          <span>正在思考</span>
        </div>
        <MarkdownBody
          :content="row.data.msg.content"
          :streaming="row.data.msg.status === 'streaming'"
          :sources="row.data.msg.sources"
        />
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
          <span class="msg-time">{{ formatClock(row.data.msg.created_at) }}</span>
        </div>
      </div>
    </template>
  </div>
  </template>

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
      <div v-if="state.pendingImage" class="pending-attachment">
        <div class="pending-thumb-wrap">
          <button
            class="pending-thumb-btn"
            type="button"
            title="预览原图"
            aria-label="预览原图"
            @click="openPendingImagePreview"
          >
            <img class="pending-thumb" :src="state.pendingImage.thumbnail" alt="截图缩略图" />
          </button>
          <button
            class="pending-remove"
            type="button"
            title="移除图片"
            aria-label="移除图片"
            :disabled="composerBusy"
            @click="clearAttachment"
          >
            <Icon name="close" />
          </button>
        </div>
        <button
          class="link-btn pending-explain"
          type="button"
          :disabled="composerBusy"
          @click="sendExplainImage"
        >
          解释图片 →
        </button>
      </div>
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
          <div ref="plusMenuRef" class="plus-menu">
            <button
              class="plus-btn"
              :class="{ 'is-open': plusMenuOpen }"
              type="button"
              :disabled="composerBusy"
              :aria-expanded="plusMenuOpen"
              aria-haspopup="menu"
              title="添加内容"
              aria-label="添加内容"
              @click="togglePlusMenu"
            >
              <Icon name="plus" />
            </button>
            <div v-if="plusMenuOpen" class="plus-pop" role="menu" aria-label="添加内容">
              <button
                class="plus-item"
                type="button"
                role="menuitem"
                :disabled="composerBusy"
                @click="chooseUpload"
              >
                <span class="plus-icon" aria-hidden="true"><Icon name="upload" /></span>
                <span class="plus-main">
                  <span class="plus-title">上传文件或图片</span>
                  <span class="plus-sub">选择本地图片</span>
                </span>
              </button>
              <button
                class="plus-item"
                type="button"
                role="menuitem"
                :disabled="composerBusy"
                @click="chooseCapture"
              >
                <span class="plus-icon" aria-hidden="true"><Icon name="capture" /></span>
                <span class="plus-main">
                  <span class="plus-title">截图提问</span>
                  <span class="plus-sub">截取屏幕区域后提问</span>
                </span>
              </button>
              <button
                class="plus-item"
                type="button"
                role="menuitem"
                :disabled="composerBusy"
                @click="chooseShareScreen"
              >
                <span class="plus-icon" aria-hidden="true"><Icon name="screen" /></span>
                <span class="plus-main">
                  <span class="plus-title">共享屏幕（全屏截图）</span>
                  <span class="plus-sub">截取整个屏幕作为附件</span>
                </span>
              </button>
            </div>
          </div>
          <button
            class="web-btn"
            :class="{ 'is-on': state.webSearch }"
            type="button"
            :disabled="composerBusy"
            :aria-pressed="state.webSearch"
            :title="state.webSearch ? '联网搜索已开启，点击关闭' : '联网搜索已关闭，点击开启'"
            :aria-label="state.webSearch ? '联网搜索已开启' : '联网搜索已关闭'"
            @click="toggleWebSearch"
          >
            <Icon name="globe" />
            <span class="web-label">联网</span>
          </button>
        </div>
        <span v-if="hasMessages" class="composer-token" title="当前会话的上下文用量（粗估）">
          {{ contextLabel }}
        </span>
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
.answer-pending {
  display: flex;
  align-items: center;
  gap: 9px;
  min-height: 28px;
  margin: 0;
  color: var(--muted);
  font-size: var(--fs-base);
  line-height: var(--lh-snug);
}
.answer-pending-dot {
  flex: none;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--accent);
  box-shadow: 0 0 0 4px var(--accent-soft);
  animation: answer-pending-breathe 1.4s ease-in-out infinite;
}
@keyframes answer-pending-breathe {
  0%, 100% { opacity: 0.45; transform: scale(0.82); }
  50% { opacity: 1; transform: scale(1); }
}
@media (prefers-reduced-motion: reduce) {
  .answer-pending-dot { animation: none; opacity: 0.8; }
}
.chat-messages {
  overflow-y: auto;
  padding: 18px 18px 10px;
  overscroll-behavior: contain;
}
.chat-messages::-webkit-scrollbar { width: 6px; }
.chat-messages::-webkit-scrollbar-thumb { background: var(--surface-3); border-radius: 99px; }
.msg-ai .msg-actions {
  opacity: 0;
  pointer-events: none;
  transition: opacity var(--dur-fast) var(--ease);
}
.msg-ai:hover .msg-actions,
.msg-ai:focus-within .msg-actions {
  opacity: 1;
  pointer-events: auto;
}
@media (hover: none) {
  .msg-ai .msg-actions {
    opacity: 1;
    pointer-events: auto;
  }
}
.msg-ai .alert { margin: 12px 0 0; }
.chat-error-dock :deep(.alert) { margin-bottom: 10px; }
.chat-code :deep(.icon-btn) { color: var(--code-muted); }
.plus-btn.is-open { background: var(--surface-3); color: var(--accent); }
.plus-item:disabled { opacity: 0.5; cursor: not-allowed; }
.empty-chip { margin-top: 18px; }
.empty-chip:disabled { opacity: 0.45; cursor: not-allowed; }
.empty-chip:disabled:hover { border-color: var(--border); background: var(--surface); color: var(--text-soft); }
.msg-user { align-items: flex-start; }
.msg-user-body {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  min-width: 0;
}
.msg-user-text {
  min-width: 0;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.msg-user-image {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 4px;
}
.msg-image {
  display: block;
  max-width: 240px;
  max-height: 240px;
  width: auto;
  height: auto;
  border: var(--stroke) solid var(--border);
  border-radius: var(--r-lg);
  background: var(--surface-2);
}
.msg-image-btn {
  display: block;
  padding: 0;
  border: none;
  border-radius: var(--r-lg);
  background: none;
  cursor: zoom-in;
}
.msg-image-btn:hover .msg-image { border-color: var(--accent); }
.msg-image-save { font-size: var(--fs-base); }
.pending-attachment {
  display: flex;
  align-items: flex-end;
  gap: var(--sp-8);
  padding: 0 0 var(--sp-8);
}
.pending-thumb-wrap {
  position: relative;
  width: 64px;
  height: 64px;
  flex: none;
}
.pending-thumb {
  display: block;
  width: 64px;
  height: 64px;
  object-fit: cover;
  border: var(--stroke) solid var(--border);
  border-radius: var(--r-lg);
  background: var(--surface-2);
}
.pending-thumb-btn {
  display: block;
  width: 64px;
  height: 64px;
  padding: 0;
  border: none;
  border-radius: var(--r-lg);
  background: none;
  cursor: zoom-in;
}
.pending-thumb-btn:hover .pending-thumb { border-color: var(--accent); }
.pending-remove {
  position: absolute;
  top: -6px;
  right: -6px;
  width: 20px;
  height: 20px;
  padding: 0;
  display: grid;
  place-items: center;
  border: var(--stroke) solid var(--border);
  border-radius: 50%;
  background: var(--surface);
  color: var(--text-soft);
  cursor: pointer;
  box-shadow: var(--shadow-soft);
}
.pending-remove:hover { color: var(--danger); }
.pending-remove:disabled { opacity: 0.45; cursor: not-allowed; }
.pending-remove svg { width: 11px; height: 11px; }
.pending-explain {
  align-self: center;
  font-size: var(--fs-base);
}
.composer-token {
  margin-left: auto;
  flex: none;
  max-width: 48%;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs-l);
  line-height: 1.4;
  user-select: none;
}
</style>
