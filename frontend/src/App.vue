<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'

const bridgeState = ref<'idle' | 'waiting' | 'ok' | 'missing'>('idle')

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

function testBridge() {
  if (!window.ipc) {
    bridgeState.value = 'missing'
    return
  }
  bridgeState.value = 'waiting'
  send({ cmd: 'ping' })
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    closePanel()
  }
}

onMounted(() => {
  window.__floatliteReceive = (message: string) => {
    if (message === 'pong') {
      bridgeState.value = 'ok'
    }
  }
  window.addEventListener('keydown', onKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  delete window.__floatliteReceive
})
</script>

<template>
  <div class="shell">
    <header class="titlebar" @mousedown="onTitlebarMouseDown">
      <div class="brand">
        <span class="logo" aria-hidden="true"></span>
        <span class="name">FloatLite</span>
        <span class="tag">原生壳 + 按需面板</span>
      </div>
      <button class="close" type="button" aria-label="关闭面板" title="关闭面板（Esc）" @click="closePanel">×</button>
    </header>

    <main class="content">
      <section class="card">
        <h1>常驻壳在运行</h1>
        <ul class="facts">
          <li><span>悬浮球</span><strong>已显示 · 可拖动</strong></li>
          <li><span>托盘</span><strong>已驻留</strong></li>
          <li><span>全局热键</span><strong>Ctrl + Shift + Space</strong></li>
        </ul>
      </section>

      <section class="card">
        <h2>按需面板</h2>
        <p class="desc">这块界面由 WebView2 承载；关闭面板即销毁 WebView2 进程，只留下原生壳。</p>
        <button class="action" type="button" :disabled="bridgeState === 'waiting'" @click="testBridge">
          {{ bridgeState === 'waiting' ? '等待 Rust 响应…' : '测试 Rust 桥接' }}
        </button>
        <p class="bridge" :data-state="bridgeState">
          <template v-if="bridgeState === 'idle'">桥接尚未测试</template>
          <template v-else-if="bridgeState === 'waiting'">JS → Rust 已发送，等待回包</template>
          <template v-else-if="bridgeState === 'ok'">Rust 桥接正常（JS → Rust → JS）</template>
          <template v-else>当前环境没有 IPC 通道（请从桌面壳打开）</template>
        </p>
      </section>

      <section class="next">
        <span class="dot"></span>
        <span>下一片：002 面板启动与内存优化（规划见 SLICES.md；AI 对话在其后）</span>
      </section>
    </main>
  </div>
</template>

<style>
:root {
  color-scheme: dark;
  font-family: "Segoe UI", "Microsoft YaHei UI", system-ui, sans-serif;
}

* {
  box-sizing: border-box;
}

html,
body,
#app {
  height: 100%;
  margin: 0;
  background: transparent;
}

body {
  overflow: hidden;
  user-select: none;
}

.shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  border: 1px solid #2a2f3a;
  border-radius: 0;
  background:
    radial-gradient(120% 80% at 100% 0%, rgba(59, 130, 246, 0.18), transparent 55%),
    #0f1218;
  color: #e7e9ee;
}

.titlebar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 44px;
  padding: 0 8px 0 14px;
  border-bottom: 1px solid #1f2530;
  background: rgba(15, 18, 24, 0.86);
  flex: none;
}

.brand {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.logo {
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: radial-gradient(circle at 35% 30%, #8fb8ff, #3b82f6 55%, #1d4ed8);
  box-shadow: 0 0 10px rgba(59, 130, 246, 0.55);
  flex: none;
}

.name {
  font-weight: 600;
  letter-spacing: 0.2px;
}

.tag {
  padding: 2px 8px;
  border: 1px solid #2b3445;
  border-radius: 999px;
  color: #93a0b5;
  font-size: 11px;
  white-space: nowrap;
}

.close {
  width: 30px;
  height: 30px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: #9aa4b5;
  font-size: 20px;
  line-height: 1;
  cursor: pointer;
}

.close:hover {
  background: #242b38;
  color: #fff;
}

.content {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 12px;
  padding: 14px;
  overflow: auto;
}

.card {
  padding: 14px;
  border: 1px solid #222a37;
  border-radius: 12px;
  background: rgba(20, 24, 33, 0.86);
}

h1 {
  margin: 0 0 10px;
  font-size: 16px;
  font-weight: 600;
}

h2 {
  margin: 0 0 8px;
  font-size: 14px;
  font-weight: 600;
}

.facts {
  display: grid;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.facts li {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  font-size: 12px;
  color: #8f9bb0;
}

.facts strong {
  color: #dfe5ef;
  font-weight: 500;
  text-align: right;
}

.desc {
  margin: 0 0 12px;
  color: #93a0b5;
  font-size: 12px;
  line-height: 1.6;
}

.action {
  width: 100%;
  padding: 9px 12px;
  border: 1px solid #2f6fdc;
  border-radius: 9px;
  background: linear-gradient(180deg, #3b82f6, #2f6fdc);
  color: #fff;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.action:disabled {
  opacity: 0.65;
  cursor: progress;
}

.bridge {
  margin: 10px 0 0;
  color: #8f9bb0;
  font-size: 12px;
}

.bridge[data-state='ok'] {
  color: #6ee7a8;
}

.bridge[data-state='missing'] {
  color: #f3a56b;
}

.next {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 4px 2px;
  color: #7d899c;
  font-size: 11px;
  line-height: 1.5;
}

.dot {
  width: 6px;
  height: 6px;
  margin-top: 5px;
  border-radius: 50%;
  background: #3b82f6;
  flex: none;
}
</style>
