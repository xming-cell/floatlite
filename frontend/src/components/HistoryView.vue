<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  state,
  backToChat,
  newChat,
  loadSession,
  deleteSession,
  setHistoryQuery,
  clearHistoryQuery,
  fetchHistoryNow,
  askClearHistory,
  cancelClearHistory,
  confirmClearHistory,
} from '../store/ai'
import type { SessionSummary } from '../lib/ai'
import { formatMessageCount, formatSessionCount, formatTrail, isToday } from '../lib/format'
import Icon from './Icon.vue'

const deleteTarget = ref<SessionSummary | null>(null)

const todaySessions = computed(() => state.sessions.filter((item) => isToday(item.updated_at)))
const earlierSessions = computed(() => state.sessions.filter((item) => !isToday(item.updated_at)))
const hasAnyResult = computed(() => state.sessions.length > 0)
const showFoot = computed(() => hasAnyResult.value || state.historyQuery.trim().length > 0)
const historyEmptyText = computed(() => {
  if (state.historyQuery.trim()) {
    return { title: '没有找到会话', sub: '换个关键词试试，或清空搜索。' }
  }
  return { title: '还没有历史会话', sub: '开始一次对话后，会话会保存在这里。' }
})

function onQueryInput(event: Event): void {
  const target = event.target as HTMLInputElement
  setHistoryQuery(target.value)
}

function clearQuery(): void {
  clearHistoryQuery()
  fetchHistoryNow()
}

function openSession(summary: SessionSummary): void {
  if (deleteTarget.value) return
  loadSession(summary.id)
}

function askDelete(summary: SessionSummary): void {
  if (summary.id === state.activeSessionId || state.deletingId !== null || state.historyClearing) return
  deleteTarget.value = summary
}

function cancelDelete(): void {
  deleteTarget.value = null
}

function confirmDelete(): void {
  const target = deleteTarget.value
  if (!target) return
  deleteTarget.value = null
  deleteSession(target.id)
}

function onRowKeydown(event: KeyboardEvent, summary: SessionSummary): void {
  if (event.target !== event.currentTarget) return
  if (event.key !== 'Enter' && event.key !== ' ') return
  event.preventDefault()
  openSession(summary)
}

function onWindowKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape' || !deleteTarget.value) return
  event.preventDefault()
  event.stopPropagation()
  cancelDelete()
}

onMounted(() => {
  window.addEventListener('keydown', onWindowKeydown, true)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onWindowKeydown, true)
})
</script>

<template>
  <div class="history-body">
    <label class="search-box history-search" aria-label="搜索会话">
      <Icon name="search" />
      <input
        class="input"
        type="text"
        placeholder="搜索会话…"
        aria-label="搜索会话"
        :value="state.historyQuery"
        @input="onQueryInput"
      />
      <button
        v-if="state.historyQuery"
        class="icon-btn xs history-clear-query"
        type="button"
        aria-label="清空搜索"
        title="清空搜索"
        @click="clearQuery"
      >
        <Icon name="close" />
      </button>
    </label>

    <div v-if="!hasAnyResult && state.historyBusy" class="history-empty">
      <span class="spinner" aria-label="正在读取历史"></span>
    </div>
    <div v-else-if="!hasAnyResult" class="history-empty">
      <b>{{ historyEmptyText.title }}</b>
      <span>{{ historyEmptyText.sub }}</span>
    </div>
    <div v-else class="hist-scroll">
      <div v-if="todaySessions.length" class="hist-group">
        <div class="hist-label">今天</div>
        <div class="list">
          <div
            v-for="summary in todaySessions"
            :key="summary.id"
            class="list-row history-row"
            :class="{ 'is-selected': state.session?.id === summary.id }"
            role="button"
            tabindex="0"
            :aria-label="'打开会话：' + summary.title"
            @click="openSession(summary)"
            @keydown="onRowKeydown($event, summary)"
          >
            <span class="list-icon"><Icon name="bubble" /></span>
            <div class="list-main">
              <div class="list-title">
                <span v-if="summary.origin === 'selection_ask'" class="origin-badge">划词追问</span>{{ summary.title }}
              </div>
              <div class="list-meta">{{ formatMessageCount(summary.message_count) }}</div>
            </div>
            <span v-if="state.sessionOpenPending && state.pendingOpenSessionId === summary.id" class="spinner"></span>
            <span v-else class="list-trail">{{ formatTrail(summary.updated_at) }}</span>
            <button
              class="icon-btn xs row-delete"
              type="button"
              :disabled="summary.id === state.activeSessionId || state.deletingId !== null || state.historyClearing"
              :aria-label="'删除会话：' + summary.title"
              :title="summary.id === state.activeSessionId ? '正在生成的会话不能删除' : '删除会话'"
              @click.stop="askDelete(summary)"
            >
              <Icon name="trash" />
            </button>
          </div>
        </div>
      </div>
      <div v-if="earlierSessions.length" class="hist-group">
        <div class="hist-label">更早</div>
        <div class="list">
          <div
            v-for="summary in earlierSessions"
            :key="summary.id"
            class="list-row history-row"
            :class="{ 'is-selected': state.session?.id === summary.id }"
            role="button"
            tabindex="0"
            :aria-label="'打开会话：' + summary.title"
            @click="openSession(summary)"
            @keydown="onRowKeydown($event, summary)"
          >
            <span class="list-icon"><Icon name="bubble" /></span>
            <div class="list-main">
              <div class="list-title">
                <span v-if="summary.origin === 'selection_ask'" class="origin-badge">划词追问</span>{{ summary.title }}
              </div>
              <div class="list-meta">{{ formatMessageCount(summary.message_count) }}</div>
            </div>
            <span v-if="state.sessionOpenPending && state.pendingOpenSessionId === summary.id" class="spinner"></span>
            <span v-else class="list-trail">{{ formatTrail(summary.updated_at) }}</span>
            <button
              class="icon-btn xs row-delete"
              type="button"
              :disabled="summary.id === state.activeSessionId || state.deletingId !== null || state.historyClearing"
              :aria-label="'删除会话：' + summary.title"
              :title="summary.id === state.activeSessionId ? '正在生成的会话不能删除' : '删除会话'"
              @click.stop="askDelete(summary)"
            >
              <Icon name="trash" />
            </button>
          </div>
        </div>
      </div>
    </div>

    <div v-if="showFoot" class="history-foot">
      <span class="history-count">{{ formatSessionCount(state.sessions.length) }}</span>
      <button
        class="link-btn danger"
        type="button"
        :disabled="state.historyClearing || state.activeSessionId !== null"
        :title="state.activeSessionId !== null ? '正在生成时不能清空历史' : '清空全部历史会话'"
        @click="askClearHistory"
      >
        <Icon name="trash" />清空历史…
      </button>
    </div>
  </div>

  <div v-if="deleteTarget" class="dialog-mask" role="dialog" aria-modal="true" aria-labelledby="delete-dialog-title">
    <div class="dialog">
      <h3 id="delete-dialog-title">删除这个会话？</h3>
      <p>“{{ deleteTarget.title }}”及其 {{ deleteTarget.message_count }} 条消息将被永久移除，此操作无法撤销。</p>
      <div class="dialog-actions">
        <button class="btn ghost sm" type="button" @click="cancelDelete">取消</button>
        <button class="btn danger sm" type="button" :disabled="state.deletingId !== null" @click="confirmDelete">删除</button>
      </div>
    </div>
  </div>

  <div v-if="state.clearConfirm" class="dialog-mask" role="dialog" aria-modal="true" aria-labelledby="clear-dialog-title">
    <div class="dialog">
      <h3 id="clear-dialog-title">清空全部历史？</h3>
      <p>将永久移除全部 {{ state.sessions.length }} 个会话及其消息，此操作无法撤销。</p>
      <div class="dialog-actions">
        <button class="btn ghost sm" type="button" @click="cancelClearHistory">取消</button>
        <button class="btn danger sm" type="button" :disabled="state.historyClearing" @click="confirmClearHistory">清空</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.history-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 14px 14px 10px;
}
.history-search { margin-bottom: 12px; }
.history-search .input { padding-right: 32px; }
.history-search .history-clear-query {
  position: absolute;
  right: 6px;
  top: 50%;
  transform: translateY(-50%);
}
.hist-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  margin: 0 -4px;
  padding: 0 4px;
  overscroll-behavior: contain;
}
.hist-scroll::-webkit-scrollbar { width: 5px; }
.hist-scroll::-webkit-scrollbar-thumb { background: var(--surface-3); border-radius: 99px; }
.hist-group + .hist-group { margin-top: 12px; }
.hist-label {
  margin: 0 0 6px 6px;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs-l);
  letter-spacing: var(--ls-label);
  text-transform: uppercase;
  color: var(--muted);
}
.history-row { cursor: pointer; }
.history-row:focus-visible { outline: 2px solid var(--accent-line); outline-offset: -2px; }
.row-delete { opacity: 0; color: var(--muted); flex: none; }
.history-row:hover .row-delete, .history-row:focus-within .row-delete { opacity: 1; }
.history-foot {
  margin-top: auto;
  padding: 12px 4px 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}
.history-count {
  font-size: var(--fs-xs-l);
  color: var(--muted);
  letter-spacing: var(--ls-tight);
}
.history-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding-bottom: 40px;
  text-align: center;
}
.history-empty b {
  font-family: var(--font-display);
  font-size: var(--fs-xl);
  letter-spacing: var(--ls-normal);
  font-weight: var(--fw-bold);
  color: var(--text);
}
.history-empty span { font-size: var(--fs-sm-l); color: var(--muted); }
.origin-badge {
  display: inline-block;
  margin-right: 5px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--surface-2);
  color: var(--muted);
  font-size: var(--fs-2xs-l);
  font-weight: var(--fw-regular);
  line-height: 1.6;
  vertical-align: 1px;
}
.dialog-mask { overflow-y: auto; }
.dialog p { overflow-wrap: anywhere; }
</style>
