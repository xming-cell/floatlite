<script setup lang="ts">
import { computed, ref } from 'vue'
import type { Source } from '../lib/ai'
import { sendCommand } from '../lib/ai'
import { showToast } from '../store/ai'
import Icon from './Icon.vue'

const props = defineProps<{
  phase: 'searching' | 'supplementing' | 'reading' | 'done' | 'failed'
  hits: number
  sources: Source[]
  streaming: boolean
  hasContent: boolean
}>()

type Kind = 'searching' | 'done' | 'failed'

const kind = computed<Kind>(() => {
  if (props.phase === 'done') return 'done'
  if (props.phase === 'failed') return 'failed'
  return 'searching'
})
const isActive = computed(() => kind.value === 'searching')
const waiting = computed(() => props.streaming && !props.hasContent)
const sourceCount = computed(() => props.sources.length || props.hits)

const title = computed(() => {
  if (props.phase === 'searching') return '正在搜索资料'
  if (props.phase === 'supplementing') return '正在补充搜索'
  if (props.phase === 'reading') return '正在阅读网页'
  if (props.phase === 'done') {
    return sourceCount.value > 0 ? `已完成搜索，找到 ${sourceCount.value} 篇资料` : '已完成搜索'
  }
  return '检索未成功，继续生成回答'
})

const detail = computed(() => {
  if (props.phase === 'searching') return '正在查找并核对公开资料'
  if (props.phase === 'supplementing') return '已有结果，正在补充更多资料'
  if (props.phase === 'reading') {
    return props.sources.length > 0
      ? `已找到 ${props.sources.length} 篇资料，正在阅读核对`
      : '正在打开并阅读相关网页'
  }
  if (props.phase === 'done' && waiting.value) return '正在整理资料，准备回答'
  return ''
})

const manualOpen = ref<boolean | null>(null)
const isOpen = computed(() => manualOpen.value ?? (waiting.value && props.sources.length > 0))
const toggleable = computed(() => props.sources.length > 0)
const toggleLabel = computed(() => {
  const count = props.sources.length
  return `${isOpen.value ? '收起' : '展开'} ${count} 篇来源`
})

function toggle(): void {
  if (!toggleable.value) return
  manualOpen.value = !isOpen.value
}

function sourceHost(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./i, '')
  } catch {
    return url
  }
}

function sourceTitle(source: Source): string {
  const title = source.title.trim()
  return title || sourceHost(source.url) || '网页'
}

function sourceTooltip(source: Source): string {
  return [source.title.trim(), source.snippet.trim(), source.url].filter(Boolean).join('\n')
}

function formatIndex(index: number): string {
  return String(index + 1).padStart(2, '0')
}

function openSource(source: Source): void {
  if (!/^https?:\/\//i.test(source.url)) {
    showToast('warn', '不支持的链接类型，未打开')
    return
  }
  if (!sendCommand({ cmd: 'open_url', url: source.url })) {
    showToast('danger', '无法打开链接，请手动复制')
  }
}
</script>

<template>
  <section class="search-activity" :class="'is-' + kind" :aria-label="`检索状态：${title}`">
    <div class="search-activity-head">
      <span class="search-activity-icon" aria-hidden="true">
        <Icon v-if="kind === 'done'" name="check" />
        <Icon v-else-if="kind === 'failed'" name="alert" />
        <Icon v-else :name="phase === 'reading' ? 'globe' : 'search'" />
      </span>
      <span class="search-activity-copy" role="status" aria-live="polite">
        <span class="search-activity-title">
          {{ title }}
          <span v-if="isActive" class="search-dots" aria-hidden="true"><i></i><i></i><i></i></span>
        </span>
        <span v-if="detail" class="search-activity-detail">
          {{ detail }}
          <span v-if="!isActive && waiting" class="search-dots" aria-hidden="true"><i></i><i></i><i></i></span>
        </span>
      </span>
      <button
        v-if="toggleable"
        class="search-toggle"
        type="button"
        :aria-expanded="isOpen"
        :aria-label="toggleLabel"
        :title="toggleLabel"
        @click="toggle"
      >
        <span>来源</span>
        <Icon name="chevron" class="search-toggle-chevron" :class="{ 'is-open': isOpen }" />
      </button>
    </div>
    <div v-if="isActive" class="search-progress" aria-hidden="true"><span></span></div>
    <ul v-if="toggleable && isOpen" class="source-list" aria-label="检索来源">
      <li v-for="(source, index) in sources" :key="source.url + '#' + index">
        <button
          class="source-item"
          type="button"
          :title="sourceTooltip(source)"
          @click="openSource(source)"
        >
          <span class="source-index" aria-hidden="true">{{ formatIndex(index) }}</span>
          <span class="source-copy">
            <span class="source-title">{{ sourceTitle(source) }}</span>
            <span class="source-host">{{ sourceHost(source.url) }}</span>
          </span>
          <Icon name="external" class="source-open" />
        </button>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.search-activity {
  margin: 0 0 12px;
  border: var(--stroke) solid var(--border-soft);
  border-radius: var(--r-xl);
  background: var(--surface-raised);
  color: var(--text-soft);
  overflow: hidden;
  transition: border-color var(--dur-base) var(--ease), background var(--dur-base) var(--ease);
}
.search-activity.is-searching {
  border-color: var(--accent-line);
  background: linear-gradient(180deg, var(--accent-soft) 0%, var(--surface) 100%);
  box-shadow: inset 0 1px 0 var(--surface);
}
.search-activity.is-failed {
  border-color: var(--warn-line);
  background: var(--warn-soft);
}
.search-activity-head {
  display: flex;
  align-items: center;
  gap: 9px;
  min-height: 48px;
  padding: 9px 10px;
}
.search-activity-icon {
  display: grid;
  flex: none;
  place-items: center;
  width: 30px;
  height: 30px;
  border-radius: 10px;
  background: var(--surface-2);
  color: var(--muted);
}
.search-activity-icon :deep(svg) { width: 15px; height: 15px; }
.is-searching .search-activity-icon {
  background: var(--accent-soft);
  color: var(--accent);
  animation: search-icon-breathe 1.8s ease-in-out infinite;
}
.is-done .search-activity-icon {
  background: var(--success-soft);
  color: var(--success);
}
.is-failed .search-activity-icon {
  background: var(--warn-line);
  color: var(--warn);
}
.search-activity-copy {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.search-activity-title {
  color: var(--text-soft);
  font-size: var(--fs-base-l);
  font-weight: var(--fw-semibold);
  line-height: 1.4;
  overflow-wrap: anywhere;
}
.is-searching .search-activity-title { color: var(--accent); }
.is-failed .search-activity-title { color: var(--warn); }
.search-activity-detail {
  color: var(--muted);
  font-size: var(--fs-sm);
  line-height: 1.45;
  overflow-wrap: anywhere;
}
.search-dots {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin-left: 3px;
  vertical-align: middle;
}
.search-dots i {
  display: block;
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: currentColor;
  opacity: 0.4;
  animation: search-dot-bounce 1.2s ease-in-out infinite;
}
.search-dots i:nth-child(2) { animation-delay: 0.16s; }
.search-dots i:nth-child(3) { animation-delay: 0.32s; }
.search-toggle {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 4px;
  padding: 4px 6px;
  border: 0;
  border-radius: var(--r-sm);
  background: transparent;
  color: var(--muted);
  font-size: var(--fs-xs-l);
  font-weight: var(--fw-medium);
  line-height: 1.2;
  transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
}
.search-toggle:hover { background: var(--accent-soft); color: var(--accent); }
.search-toggle-chevron {
  width: 12px;
  height: 12px;
  transition: transform var(--dur-base) var(--ease);
}
.search-toggle-chevron.is-open { transform: rotate(180deg); }
.search-progress {
  position: relative;
  height: 2px;
  overflow: hidden;
  background: var(--accent-soft);
}
.search-progress span {
  position: absolute;
  inset: 0 auto 0 0;
  width: 34%;
  border-radius: var(--r-pill);
  background: linear-gradient(90deg, transparent, var(--accent), transparent);
  animation: search-progress-sweep 1.45s cubic-bezier(0.4, 0, 0.2, 1) infinite;
}
.source-list {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(228px, 1fr));
  gap: 6px;
  margin: 0;
  padding: 0 10px 10px;
  list-style: none;
}
.source-list li { display: flex; min-width: 0; }
.source-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  min-width: 0;
  padding: 8px 9px;
  border: var(--stroke) solid var(--border-soft);
  border-radius: var(--r-md);
  background: var(--surface);
  color: var(--text-soft);
  font-family: var(--font);
  text-align: left;
  transition: border-color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease), transform var(--dur-fast) var(--ease);
}
.source-item:hover {
  border-color: var(--accent-line);
  background: var(--surface-chip-hover);
}
.source-item:active { transform: translateY(1px); }
.source-index {
  display: grid;
  flex: none;
  place-items: center;
  width: 24px;
  height: 24px;
  border-radius: 7px;
  background: var(--accent-soft);
  color: var(--accent);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs-l);
  font-weight: var(--fw-semibold);
  line-height: 1;
}
.source-copy {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}
.source-title {
  display: -webkit-box;
  overflow: hidden;
  color: var(--text-soft);
  font-size: var(--fs-base);
  font-weight: var(--fw-medium);
  line-height: 1.4;
  overflow-wrap: anywhere;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}
.source-host {
  overflow: hidden;
  color: var(--muted);
  font-size: var(--fs-xs-l);
  line-height: 1.35;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.source-open {
  flex: none;
  width: 12px;
  height: 12px;
  color: var(--faint);
  transition: color var(--dur-fast) var(--ease), transform var(--dur-fast) var(--ease);
}
.source-item:hover .source-open {
  color: var(--accent);
  transform: translate(1px, -1px);
}
@keyframes search-dot-bounce {
  0%, 70%, 100% { opacity: 0.32; transform: translateY(0); }
  35% { opacity: 1; transform: translateY(-2px); }
}
@keyframes search-progress-sweep {
  0% { transform: translateX(-110%); }
  100% { transform: translateX(300%); }
}
@keyframes search-icon-breathe {
  0%, 100% { transform: scale(0.94); opacity: 0.74; }
  50% { transform: scale(1); opacity: 1; }
}
@media (prefers-reduced-motion: reduce) {
  .search-activity, .search-toggle, .search-toggle-chevron, .source-item, .source-open { transition: none; }
  .search-dots i, .search-progress span, .is-searching .search-activity-icon { animation: none; }
  .search-dots i { opacity: 0.62; }
  .search-progress span { width: 100%; transform: none; opacity: 0.45; }
}
</style>
