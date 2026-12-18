<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'

const loading = ref(true)
let revealTimer: number | null = null
const draft = ref('')
const composerFocused = ref(false)
const textarea = ref<HTMLTextAreaElement | null>(null)
const resizeEdges = ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw'] as const
type ResizeEdge = (typeof resizeEdges)[number]

function send(payload: Record<string, unknown>) {
  window.ipc?.postMessage(JSON.stringify(payload))
}

function closePanel() {
  send({ cmd: 'close' })
}

function onTitlebarMouseDown(event: MouseEvent) {
  if (event.button !== 0) return
  const target = event.target as HTMLElement | null
  if (target?.closest('button, a, input, textarea, select')) return
  send({ cmd: 'drag' })
}

function focusDraft() {
  const el = textarea.value
  if (!el) return
  el.focus()
  const end = el.value.length
  el.setSelectionRange(end, end)
}

function onSend() {
  if (!draft.value.trim()) return
  // 对话能力在 004 接入；本片只保留输入与桥接。
}

function startResize(edge: ResizeEdge, event: PointerEvent) {
  if (event.button !== 0) return
  event.preventDefault()
  event.stopPropagation()
  send({ cmd: 'resize', edge })
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    closePanel()
  }
}

function markShown() {
  if (!loading.value) return
  // 接续 QW-2 骨架屏至少一帧，再把内容层切到就绪空态。
  revealTimer = window.setTimeout(() => {
    revealTimer = null
    loading.value = false
    nextTick(focusDraft)
  }, 180)
}

onMounted(() => {
  window.__floatliteReceive = (message: string) => {
    if (message === 'pong') {
      // 桥接自检回包；本片无需额外状态。
    }
  }
  window.__floatliteShown = () => {
    markShown()
  }
  window.addEventListener('keydown', onKeydown)
  // 页面挂载完成主动握手；Rust 若处于可见状态会补发显示通知，避免通知早于挂载而丢失。
  // 纯浏览器预览没有 wry IPC，直接退出骨架屏以便查看静态界面。
  if (window.ipc) {
    send({ cmd: 'ready' })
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
  delete window.__floatliteShown
})
</script>

<template>
  <main class="panel" aria-label="FloatLite 面板 · 新会话">
    <header class="titlebar" @mousedown="onTitlebarMouseDown">
      <div class="brand">
        <span class="mark" aria-hidden="true">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4 4h16v12.5h-8.6L7 20.5v-4H4z" />
          </svg>
        </span>
        <span class="wordmark">FloatLite</span>
        <span class="brand-state"><span class="dot"></span>{{ loading ? '加载中' : '就绪' }}</span>
      </div>
      <div class="bar-actions">
        <template v-if="!loading">
          <button class="icon-btn" type="button" aria-label="历史" title="历史">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
              <path d="M3 3v5h5" />
              <path d="M12 7v5l3 2" />
            </svg>
          </button>
          <button class="icon-btn" type="button" aria-label="设置" title="设置">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M4 7h9M18 7h2M4 17h2M11 17h9" />
              <circle cx="15.5" cy="7" r="2" />
              <circle cx="8.5" cy="17" r="2" />
            </svg>
          </button>
        </template>
        <button class="icon-btn" type="button" aria-label="关闭" title="关闭" @click="closePanel">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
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
      <template v-else>
        <div class="empty-screen">
          <div class="empty-hero">
            <div class="empty-kicker">新会话</div>
            <h1 class="empty-title">把问题<br />写在这里。</h1>
            <p class="empty-sub">可以是一句话，也可以是一段还没整理好的文字。</p>
          </div>
          <div class="empty-spacer"></div>
        </div>
        <div class="composer-dock empty-composer">
          <div class="composer" :class="{ 'is-focus': composerFocused }" role="group" aria-label="输入区">
            <textarea
              ref="textarea"
              v-model="draft"
              class="composer-input"
              rows="1"
              placeholder="问点什么，或者粘贴一段文字…"
              aria-label="输入消息"
              @focus="composerFocused = true"
              @blur="composerFocused = false"
            ></textarea>
            <div class="composer-bar">
              <div class="composer-tools">
                <details class="plus-menu">
                  <summary class="plus-btn" title="添加内容" aria-label="添加内容">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
                      <path d="M12 5v14M5 12h14" />
                    </svg>
                  </summary>
                  <div class="plus-pop" role="menu" aria-label="添加内容">
                    <div class="plus-head">添加</div>
                    <button class="plus-item" type="button" role="menuitem">
                      <span class="plus-icon" aria-hidden="true">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                          <path d="M12 16V5" />
                          <path d="M8 9l4-4 4 4" />
                          <path d="M5 15v3a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-3" />
                        </svg>
                      </span>
                      <span class="plus-main">
                        <span class="plus-title">上传文件或图片</span>
                        <span class="plus-sub">文本、PDF、图片</span>
                      </span>
                    </button>
                    <button class="plus-item" type="button" role="menuitem">
                      <span class="plus-icon" aria-hidden="true">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                          <path d="M4 8V5a1 1 0 0 1 1-1h3" />
                          <path d="M16 4h3a1 1 0 0 1 1 1v3" />
                          <path d="M20 16v3a1 1 0 0 1-1 1h-3" />
                          <path d="M8 20H5a1 1 0 0 1-1-1v-3" />
                          <circle cx="12" cy="12" r="2.5" />
                        </svg>
                      </span>
                      <span class="plus-main">
                        <span class="plus-title">截图提问</span>
                        <span class="plus-sub">截取屏幕区域后提问</span>
                      </span>
                    </button>
                  </div>
                </details>
              </div>
              <button
                class="send-btn"
                type="button"
                aria-label="发送"
                title="发送"
                :disabled="!draft.trim()"
                @click="onSend"
              >
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                  <path d="M12 19V5M6 11l6-6 6 6" />
                </svg>
              </button>
            </div>
          </div>
        </div>
      </template>
    </div>

    <footer class="statusbar">
      <span class="status-left">
        <span class="dot"></span>{{ loading ? '内容载入中' : '就绪' }}
      </span>
      <span v-if="loading" class="status-right"><kbd>Esc</kbd></span>
      <span v-else class="status-right"><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>Space</kbd></span>
    </footer>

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
textarea {
  font: inherit;
  color: inherit;
}

button {
  cursor: pointer;
}

svg {
  display: block;
}

.composer-input {
  user-select: text;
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
}
</style>
