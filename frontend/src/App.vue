<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  state,
  handleAiMessage,
  requestSync,
  openConfig,
  openHistory,
  backToChat,
  newChat,
  startSelectionAsk,
  stopGeneration,
  cancelClearHistory,
  closeKeyDialog,
  closeModelDialog,
  toggleContextPopover,
  closeContextPopover,
  closeImagePreview,
  handleImagePreview,
  showToast,
} from './store/ai'
import { computeContextStats, formatTokenCount } from './lib/context'
import ChatView from './components/ChatView.vue'
import HistoryView from './components/HistoryView.vue'
import ConfigView from './components/ConfigView.vue'
import ImagePreview from './components/ImagePreview.vue'
import Icon from './components/Icon.vue'

const loading = ref(true)
let revealTimer: number | null = null
const resizeEdges = ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw'] as const
type ResizeEdge = (typeof resizeEdges)[number]

function send(payload: Record<string, unknown>): void {
  window.ipc?.postMessage(JSON.stringify(payload))
}

function closePanel(): void {
  send({ cmd: 'close' })
}

function onTitlebarMouseDown(event: MouseEvent): void {
  if (event.button !== 0) return
  const target = event.target as HTMLElement | null
  if (target?.closest('button, a, input, textarea, select')) return
  send({ cmd: 'drag' })
}

function startResize(edge: ResizeEdge, event: PointerEvent): void {
  if (event.button !== 0) return
  event.preventDefault()
  event.stopPropagation()
  send({ cmd: 'resize', edge })
}

const brandText = computed(() => {
  if (loading.value) return '加载中'
  if (state.activeSessionId !== null) return state.activeState === 'stopping' ? '停止中' : '生成中'
  if (!state.synced) return '就绪'
  if (!state.configured) return '未配置'
  return '就绪'
})

const brandDot = computed(() => {
  if (loading.value) return ''
  if (state.activeSessionId !== null) return state.activeState === 'stopping' ? 'warn' : ''
  if (!state.synced) return 'muted'
  if (!state.configured) return 'warn'
  return ''
})

const statusLeftText = computed(() => {
  if (loading.value) return '内容载入中'
  if (state.view === 'history') return '本地历史'
  if (state.view === 'config') return '本地配置'
  if (state.activeSessionId !== null) return state.activeState === 'stopping' ? '正在停止…' : '生成中…'
  if (!state.synced) return '就绪'
  if (!state.configured) return '尚未配置 AI'
  return '就绪'
})

const statusLeftDot = computed(() => {
  if (loading.value) return ''
  if (state.view === 'history' || state.view === 'config') return 'muted'
  if (state.activeSessionId !== null) return state.activeState === 'stopping' ? 'warn' : ''
  if (!state.synced) return 'muted'
  if (!state.configured) return 'warn'
  return ''
})

const statusRight = computed(() => {
  if (loading.value) return 'close'
  if (state.view === 'chat' && state.activeSessionId !== null) return 'stop'
  if (state.view === 'history' || state.view === 'config') return 'close'
  return 'hotkey'
})

const newChatDisabled = computed(
  () => state.activeSessionId !== null || state.sendPending || state.regeneratePending,
)

const contextAnchor = ref<HTMLElement | null>(null)
const hasMessages = computed(() => (state.session?.messages.length ?? 0) > 0)
const showContextIndicator = computed(
  () => !loading.value && state.view === 'chat' && hasMessages.value,
)
const contextStats = computed(() => {
  const messages = state.session?.messages ?? []
  const usage =
    state.session && state.contextUsageSessionId === state.session.id ? state.contextUsage : null
  const searchTokens =
    state.session && state.searchStatus?.sessionId === state.session.id
      ? state.searchStatus.injectionTokens
      : 0
  return computeContextStats(messages, state.draft, state.contextLimit, usage, searchTokens)
})
const contextLabel = computed(() => {
  const stats = contextStats.value
  const prefix = stats.estimated ? '≈' : ''
  if (stats.percent !== null) return `上下文 ${prefix}${stats.percent}%`
  return `${prefix}${formatTokenCount(stats.totalTokens)} tokens`
})
const contextSummary = computed(() => {
  const stats = contextStats.value
  const prefix = stats.estimated ? '≈ ' : ''
  const total = stats.totalTokens.toLocaleString('en-US')
  if (stats.limit !== null) {
    const limit = stats.limit.toLocaleString('en-US')
    return `${prefix}${total} / ${limit} tokens（${stats.percent}%）`
  }
  return `${prefix}${total} tokens（未设置上限）`
})
const contextBarWidth = computed(() => {
  const pct = contextStats.value.percent ?? 0
  return `${Math.min(100, Math.max(pct > 0 ? 2 : 0, pct))}%`
})

function openConfigFromContext(): void {
  closeContextPopover()
  openConfig()
}

function newChatFromContext(): void {
  if (newChatDisabled.value) return
  closeContextPopover()
  newChat()
}

function onGlobalPointerDown(event: PointerEvent): void {
  if (!state.contextPopoverOpen) return
  const root = contextAnchor.value
  const target = event.target as Node | null
  if (root && target && root.contains(target)) return
  closeContextPopover()
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape') return
  if (state.imagePreview) {
    event.preventDefault()
    closeImagePreview()
    return
  }
  if (state.modelDialogOpen) {
    event.preventDefault()
    closeModelDialog()
    return
  }
  if (state.keyDialogOpen) {
    event.preventDefault()
    closeKeyDialog()
    return
  }
  if (state.clearConfirm) {
    event.preventDefault()
    cancelClearHistory()
    return
  }
  if (state.contextPopoverOpen) {
    event.preventDefault()
    closeContextPopover()
    return
  }
  if (state.view === 'chat' && state.activeSessionId !== null) {
    event.preventDefault()
    if (state.activeState === 'streaming') stopGeneration()
    return
  }
  closePanel()
}

function markShown(): void {
  if (!loading.value || revealTimer !== null) return
  // 接续 QW-2 骨架屏至少一帧，再把内容层切到就绪界面。
  revealTimer = window.setTimeout(() => {
    revealTimer = null
    loading.value = false
  }, 180)
}

onMounted(() => {
  window.__floatliteReceive = (message: unknown) => {
    if (message && typeof message === 'object') handleAiMessage(message)
  }
  window.__floatliteToast = (message: string, level?: 'info' | 'error' | 'success') => {
    showToast(level === 'error' ? 'danger' : level === 'success' ? 'success' : 'info', message)
  }
  window.__floatliteShown = () => markShown()
  window.__floatliteOpenConfig = () => openConfig()
  window.__floatliteAsk = (prompt: string, answer: string, question: string) =>
    startSelectionAsk(prompt, answer, question)
  window.__floatliteImagePreview = (result) => handleImagePreview(result)
  window.addEventListener('keydown', onKeydown)
  document.addEventListener('pointerdown', onGlobalPointerDown)
  // 页面挂载完成主动握手；Rust 若处于可见状态会补发显示通知，避免通知早于挂载而丢失。
  // 纯浏览器预览没有 wry IPC，直接退出骨架屏以便查看静态界面。
  if (window.ipc) {
    send({ cmd: 'ready' })
    requestSync()
  } else {
    markShown()
  }
})

onBeforeUnmount(() => {
  if (revealTimer !== null) {
    window.clearTimeout(revealTimer)
    revealTimer = null
  }
  window.removeEventListener('keydown', onKeydown)
  document.removeEventListener('pointerdown', onGlobalPointerDown)
  delete window.__floatliteReceive
  delete window.__floatliteToast
  delete window.__floatliteShown
  delete window.__floatliteOpenConfig
  delete window.__floatliteAsk
  delete window.__floatliteImagePreview
})
</script>

<template>
  <main class="panel" :aria-label="'FloatLite 面板 · ' + (state.view === 'chat' ? '对话' : state.view === 'history' ? '历史' : 'AI 配置')">
    <header class="titlebar" @mousedown="onTitlebarMouseDown">
      <div v-if="state.view === 'chat'" class="brand">
        <span class="mark" aria-hidden="true"><Icon name="mark" /></span>
        <span class="wordmark">FloatLite</span>
        <span class="brand-state"><span class="dot" :class="brandDot"></span>{{ brandText }}</span>
        <span v-if="state.session?.origin === 'selection_ask'" class="brand-origin">划词追问</span>
      </div>
      <div v-else class="bar-nav">
        <button class="icon-btn" type="button" aria-label="返回对话" title="返回对话" @click="backToChat">
          <Icon name="back" />
        </button>
        <span class="bar-title">{{ state.view === 'history' ? '历史' : 'AI 配置' }}</span>
      </div>
      <div class="bar-actions">
        <template v-if="state.view === 'chat' && !loading">
          <button
            class="icon-btn"
            type="button"
            aria-label="新建会话"
            title="新建会话"
            :disabled="newChatDisabled"
            @click="newChat"
          >
            <Icon name="plus" />
          </button>
          <button class="icon-btn" type="button" aria-label="历史" title="历史" @click="openHistory">
            <Icon name="history" />
          </button>
          <button class="icon-btn" type="button" aria-label="AI 配置" title="AI 配置" @click="openConfig()">
            <Icon name="settings" />
          </button>
        </template>
        <template v-else-if="state.view === 'history'">
          <button
            class="icon-btn"
            type="button"
            aria-label="新建会话"
            title="新建会话"
            :disabled="newChatDisabled"
            @click="newChat"
          >
            <Icon name="plus" />
          </button>
        </template>
        <button class="icon-btn" type="button" aria-label="关闭" title="关闭" @click="closePanel">
          <Icon name="close" />
        </button>
      </div>
    </header>

    <div class="view">
      <template v-if="loading">
        <div class="quick-skeleton" aria-label="内容加载中">
          <div class="skeleton-msg">
            <span class="skeleton-avatar"></span>
            <div class="skeleton-lines">
              <span class="skeleton-line" style="width: 36%;"></span>
              <span class="skeleton-line" style="width: 72%;"></span>
              <span class="skeleton-line" style="width: 58%;"></span>
            </div>
          </div>
          <div class="skeleton-msg">
            <span class="skeleton-avatar" style="border-radius: 50%;"></span>
            <div class="skeleton-lines">
              <span class="skeleton-line" style="width: 26%;"></span>
              <span class="skeleton-line" style="width: 82%;"></span>
              <span class="skeleton-line" style="width: 64%;"></span>
              <span class="skeleton-line" style="width: 44%;"></span>
            </div>
          </div>
          <div class="skeleton-box">
            <span class="skeleton-line" style="width: 88%;"></span>
            <span class="skeleton-line" style="width: 56%;"></span>
            <span class="skeleton-line" style="width: 30%;"></span>
          </div>
        </div>
      </template>
      <ChatView v-else-if="state.view === 'chat'" />
      <HistoryView v-else-if="state.view === 'history'" />
      <ConfigView v-else />
    </div>

    <footer class="statusbar">
      <span class="status-left">
        <span class="dot" :class="statusLeftDot"></span>{{ statusLeftText }}
      </span>
      <div v-if="showContextIndicator" ref="contextAnchor" class="ctx-anchor">
        <button
          class="ctx-pill"
          :class="'is-' + contextStats.level"
          type="button"
          :aria-expanded="state.contextPopoverOpen"
          aria-haspopup="dialog"
          title="查看上下文明细"
          @click="toggleContextPopover"
        >
          <span class="ctx-dot" aria-hidden="true"></span>
          <span>{{ contextLabel }}</span>
        </button>
        <div v-if="state.contextPopoverOpen" class="ctx-pop" role="dialog" aria-label="上下文明细">
          <div class="ctx-pop-head">
            <b>上下文明细</b>
            <button class="icon-btn xs" type="button" aria-label="关闭" @click="closeContextPopover">
              <Icon name="close" />
            </button>
          </div>
          <div class="ctx-summary">{{ contextSummary }}</div>
          <div v-if="contextStats.limit !== null" class="ctx-bar" aria-hidden="true">
            <span class="ctx-bar-fill" :class="'is-' + contextStats.level" :style="{ width: contextBarWidth }"></span>
          </div>
          <dl class="ctx-list">
            <div class="ctx-row">
              <dt>系统提示</dt>
              <dd>{{ contextStats.systemTokens.toLocaleString('en-US') }}</dd>
            </div>
            <div class="ctx-row">
              <dt>工具定义</dt>
              <dd>{{ contextStats.toolTokens.toLocaleString('en-US') }}</dd>
            </div>
            <div class="ctx-row">
              <dt>对话消息</dt>
              <dd>≈ {{ contextStats.messageTokens.toLocaleString('en-US') }}</dd>
            </div>
            <div class="ctx-row">
              <dt>本次检索资料</dt>
              <dd>{{ contextStats.searchTokens > 0 ? '≈ ' : '' }}{{ contextStats.searchTokens.toLocaleString('en-US') }}</dd>
            </div>
            <div v-if="contextStats.serverPromptTokens !== null" class="ctx-row is-meta">
              <dt>服务端实测（上次请求）</dt>
              <dd>{{ contextStats.serverPromptTokens.toLocaleString('en-US') }}</dd>
            </div>
            <div v-if="contextStats.draftTokens > 0" class="ctx-row is-meta">
              <dt>输入草稿</dt>
              <dd>≈ {{ contextStats.draftTokens.toLocaleString('en-US') }}</dd>
            </div>
          </dl>
          <div v-if="contextStats.level !== 'normal'" class="ctx-warn">
            <span>{{ contextStats.level === 'danger' ? '上下文已接近上限，建议立即新建会话。' : '上下文已超过 70%，可新建会话以保持回复质量。' }}</span>
            <button class="btn sm secondary" type="button" :disabled="newChatDisabled" @click="newChatFromContext">
              新建会话
            </button>
          </div>
          <div class="ctx-pop-foot">
            <span class="ctx-note">不自动截断历史 · 粗估标 ≈</span>
            <button class="link-btn" type="button" @click="openConfigFromContext">设置上限</button>
          </div>
        </div>
      </div>
      <span v-if="statusRight === 'stop'" class="status-right"><kbd>Esc</kbd><span>停止</span></span>
      <span v-else-if="statusRight === 'close'" class="status-right"><kbd>Esc</kbd><span>关闭</span></span>
      <span v-else class="status-right"><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>Space</kbd></span>
    </footer>

    <div v-if="state.toast" class="toast-host" aria-live="polite">
      <div class="toast" :class="'is-' + state.toast.kind"><span class="toast-dot"></span>{{ state.toast.text }}</div>
    </div>

    <ImagePreview />

    <div
      v-for="edge in resizeEdges"
      :key="edge"
      class="resize-handle"
      :class="`resize-${edge}`"
      aria-hidden="true"
      @pointerdown="startResize(edge, $event)"
    ></div>
  </main>
</template>

<style>
*,
*::before,
*::after {
  box-sizing: border-box;
}

html,
body,
#app {
  width: 100%;
  height: 100%;
  margin: 0;
  padding: 0;
}

body {
  overflow: hidden;
  user-select: none;
  color: var(--text);
  font-family: var(--font);
  font-size: var(--fs-base-l);
  line-height: var(--lh-normal);
  background: var(--canvas);
  -webkit-font-smoothing: antialiased;
}

#app {
  display: flex;
}

.panel {
  width: 100%;
  height: 100%;
}

.brand-origin {
  flex: none;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--surface-2);
  color: var(--muted);
  font-size: var(--fs-2xs-l);
  line-height: 1.5;
  white-space: nowrap;
}

/* 四边 / 四角拖动缩放手柄：只负责把起点交给 Rust 进入系统缩放循环。 */
.resize-handle {
  position: absolute;
  z-index: 20;
  touch-action: none;
}

.resize-n { top: 0; left: 10px; right: 10px; height: 5px; cursor: ns-resize; }
.resize-s { bottom: 0; left: 10px; right: 10px; height: 5px; cursor: ns-resize; }
.resize-e { right: 0; top: 10px; bottom: 10px; width: 5px; cursor: ew-resize; }
.resize-w { left: 0; top: 10px; bottom: 10px; width: 5px; cursor: ew-resize; }
.resize-ne { top: 0; right: 0; width: 14px; height: 14px; cursor: nesw-resize; }
.resize-nw { top: 0; left: 0; width: 14px; height: 14px; cursor: nwse-resize; }
.resize-se { bottom: 0; right: 0; width: 14px; height: 14px; cursor: nwse-resize; }
.resize-sw { bottom: 0; left: 0; width: 14px; height: 14px; cursor: nesw-resize; }

button,
textarea,
input,
select {
  font: inherit;
  color: inherit;
}

button {
  cursor: pointer;
}

svg {
  display: block;
}

input,
textarea,
.composer-input,
.msg-body,
.msg-user {
  user-select: text;
}

.link-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.dot.success {
  background: var(--success);
}

.ctx-anchor {
  position: relative;
  margin-left: auto;
  display: inline-flex;
  align-items: center;
}

.ctx-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 7px;
  border: var(--stroke) solid transparent;
  border-radius: var(--r-pill);
  background: transparent;
  color: var(--muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs-l);
  line-height: 1.4;
  white-space: nowrap;
}

.ctx-pill:hover {
  background: var(--surface-2);
  border-color: var(--border);
  color: var(--text);
}

.ctx-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--faint);
  flex: none;
}

.ctx-pill.is-warn {
  color: var(--warn);
}

.ctx-pill.is-warn .ctx-dot {
  background: var(--warn);
}

.ctx-pill.is-danger {
  color: var(--danger);
}

.ctx-pill.is-danger .ctx-dot {
  background: var(--danger);
}

.ctx-pop {
  position: absolute;
  right: 0;
  bottom: calc(100% + 10px);
  z-index: 15;
  width: 268px;
  padding: 12px;
  border: var(--stroke) solid var(--border);
  border-radius: var(--r-lg);
  background: var(--surface);
  color: var(--text);
  box-shadow: var(--shadow-pop, var(--shadow-window));
  font-family: var(--font);
  font-size: var(--fs-xs-l);
  line-height: var(--lh-snug);
}

.ctx-pop-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 6px;
}

.ctx-pop-head b {
  font-size: var(--fs-sm);
  font-weight: var(--fw-semibold, 600);
}

.ctx-summary {
  font-family: var(--font-mono);
  font-size: var(--fs-xs-l);
  color: var(--text-soft);
  margin-bottom: 8px;
}

.ctx-bar {
  height: 5px;
  border-radius: 99px;
  background: var(--surface-3);
  overflow: hidden;
  margin-bottom: 10px;
}

.ctx-bar-fill {
  display: block;
  height: 100%;
  border-radius: 99px;
  background: var(--accent);
}

.ctx-bar-fill.is-warn {
  background: var(--warn);
}

.ctx-bar-fill.is-danger {
  background: var(--danger);
}

.ctx-list {
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.ctx-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.ctx-row dt {
  color: var(--muted);
}

.ctx-row dd {
  margin: 0;
  font-family: var(--font-mono);
  color: var(--text);
}

.ctx-row.is-meta {
  padding-top: 4px;
  border-top: var(--stroke) solid var(--border-soft);
}

.ctx-row.is-meta dt {
  color: var(--text-soft);
}

.ctx-warn {
  margin-top: 10px;
  padding: 8px;
  border-radius: var(--r-md);
  background: var(--surface-2);
  display: flex;
  flex-direction: column;
  gap: 6px;
  color: var(--text-soft);
}

.ctx-warn .btn {
  align-self: flex-start;
}

.ctx-pop-foot {
  margin-top: 10px;
  padding-top: 8px;
  border-top: var(--stroke) solid var(--border-soft);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.ctx-note {
  color: var(--muted);
  font-size: var(--fs-2xs-l);
}

.toast-host {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 46px;
  z-index: 9;
  display: flex;
  justify-content: center;
  pointer-events: none;
}

.toast-host .toast {
  pointer-events: auto;
  max-width: calc(100% - 32px);
}

.caret {
  display: inline-block;
  width: 7px;
  height: 15px;
  margin-left: 3px;
  vertical-align: -2px;
  border-radius: 1px;
  background: var(--accent);
  animation: caret-blink 1s steps(1) infinite;
}

@keyframes caret-blink {
  0%, 50% { opacity: 1; }
  50.01%, 100% { opacity: 0; }
}

.msg-body .md-link {
  color: var(--accent);
  text-decoration: underline;
  text-decoration-color: var(--accent-line);
  text-decoration-thickness: 1px;
  text-underline-offset: 3px;
  cursor: pointer;
}

.msg-body .md-link:hover {
  text-decoration-color: var(--accent);
}

.msg-body .md-link.is-blocked {
  color: var(--muted);
  text-decoration: line-through;
  cursor: default;
}

.msg-body .md-cite {
  display: inline-flex;
  align-items: center;
  max-width: 12em;
  margin: 0 2px;
  padding: 0 6px;
  border-radius: var(--r-pill);
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 0.82em;
  line-height: 1.7;
  vertical-align: 1px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  cursor: pointer;
}

.msg-body .md-cite:hover {
  background: var(--accent-line);
}

.msg-body .md-image-ref {
  color: var(--muted);
}

.quick-skeleton {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 18px 20px 16px;
  min-height: 0;
}

.skeleton-msg {
  display: flex;
  gap: 10px;
  align-items: flex-start;
}

.skeleton-avatar {
  width: 26px;
  height: 26px;
  border-radius: 8px;
  background: var(--surface-3);
  flex: none;
}

.skeleton-lines {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 4px;
}

.skeleton-line {
  display: block;
  height: 10px;
  border-radius: var(--r-pill);
  background: var(--surface-3);
}

.skeleton-box {
  margin-top: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  border: var(--stroke) solid var(--border);
  border-radius: var(--r-xl);
  background: var(--surface);
}

.skeleton-box .skeleton-line {
  height: 9px;
}

.empty-screen {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 54px 32px 0;
}

.empty-hero {
  position: relative;
}

.empty-kicker {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 18px;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  letter-spacing: var(--ls-eyebrow);
  text-transform: uppercase;
  color: var(--muted);
}

.empty-kicker::before {
  content: "";
  width: 18px;
  height: var(--stroke);
  background: var(--accent);
}

.empty-title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--fs-5xl);
  font-weight: var(--fw-bold);
  line-height: var(--lh-hero);
  letter-spacing: var(--ls-normal);
  color: var(--text);
}

.empty-sub {
  margin: 16px 0 0;
  max-width: 300px;
  font-size: var(--fs-md);
  line-height: var(--lh-relaxed);
  color: var(--muted);
}

.empty-spacer {
  flex: 1;
}

.empty-composer {
  padding-top: 0;
}

.empty-composer .composer {
  background: var(--surface);
}

@media (max-width: 380px), (max-height: 520px) {
  .empty-screen { padding: 32px 24px 0; }
  .empty-kicker { margin-bottom: 12px; }
  .empty-title { font-size: var(--fs-4xl); }
  .empty-sub { margin-top: 12px; }
}

@media (prefers-reduced-motion: reduce) {
  *,
  *::before,
  *::after {
    transition-duration: 0.01ms !important;
    animation-duration: 0.01ms !important;
  }
  .caret {
    animation: none;
    opacity: 1;
  }
}
</style>
