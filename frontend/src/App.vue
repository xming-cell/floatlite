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
  showToast,
} from './store/ai'
import ChatView from './components/ChatView.vue'
import HistoryView from './components/HistoryView.vue'
import ConfigView from './components/ConfigView.vue'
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

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape') return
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
  window.addEventListener('keydown', onKeydown)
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
  delete window.__floatliteReceive
  delete window.__floatliteToast
  delete window.__floatliteShown
  delete window.__floatliteOpenConfig
  delete window.__floatliteAsk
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
      <span v-if="statusRight === 'stop'" class="status-right"><kbd>Esc</kbd><span>停止</span></span>
      <span v-else-if="statusRight === 'close'" class="status-right"><kbd>Esc</kbd><span>关闭</span></span>
      <span v-else class="status-right"><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>Space</kbd></span>
    </footer>

    <div v-if="state.toast" class="toast-host" aria-live="polite">
      <div class="toast" :class="'is-' + state.toast.kind"><span class="toast-dot"></span>{{ state.toast.text }}</div>
    </div>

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
  text-underline-offset: 2px;
  cursor: pointer;
}

.msg-body .md-link.is-blocked {
  color: var(--muted);
  text-decoration: line-through;
  cursor: default;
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
