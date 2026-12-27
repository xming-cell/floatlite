<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import type { ToolTrace } from '../lib/ai'
import Icon from './Icon.vue'

const props = defineProps<{
  traces: ToolTrace[]
  streaming: boolean
  hasContent: boolean
}>()

const TOOL_LABELS: Record<string, string> = {
  calculate: '计算器',
  convert_units: '单位换算',
  solve_equations: '方程求解',
  current_datetime: '当前时间',
}

function toolLabel(name: string): string {
  return TOOL_LABELS[name] ?? '工具'
}

const failedCount = computed(() => props.traces.filter((trace) => trace.status === 'error').length)
const waiting = computed(() => props.streaming && !props.hasContent)
const manualOpen = ref<boolean | null>(null)
const isOpen = computed(() => manualOpen.value ?? (waiting.value && props.traces.length > 0))
const summary = computed(() => {
  const count = props.traces.length
  if (count === 0) return ''
  if (failedCount.value > 0) return `已使用 ${count} 次工具 · ${failedCount.value} 次未成功`
  const names = Array.from(new Set(props.traces.map((trace) => toolLabel(trace.name))))
  return `已使用 ${count} 次工具 · ${names.join('、')}`
})
const detail = computed(() => {
  if (waiting.value) return '工具已返回，正在整理答案'
  if (failedCount.value > 0) return '部分工具未成功，可按提示修正或重试'
  return ''
})
const toggleLabel = computed(
  () => `${isOpen.value ? '收起' : '展开'}工具调用详情（${props.traces.length} 次）`,
)
const listId = `tool-activity-${useId()}`

function statusLabel(trace: ToolTrace): string {
  return trace.status === 'error' ? '未成功' : '完成'
}

function toggle(): void {
  if (!props.traces.length) return
  manualOpen.value = !isOpen.value
}
</script>

<template>
  <section
    class="tool-activity"
    :class="{ 'is-waiting': waiting && traces.length > 0 }"
    aria-label="工具调用"
    aria-live="polite"
  >
    <button
      class="tool-toggle"
      type="button"
      :aria-expanded="isOpen"
      :aria-controls="listId"
      :aria-label="toggleLabel"
      :title="toggleLabel"
      @click="toggle"
    >
      <span class="tool-activity-icon" aria-hidden="true"><Icon name="calculator" /></span>
      <span class="tool-activity-copy">
        <span class="tool-activity-title">{{ summary }}</span>
        <span v-if="detail" class="tool-activity-detail">
          {{ detail }}
          <span v-if="waiting" class="tool-dots" aria-hidden="true"><i></i><i></i><i></i></span>
        </span>
      </span>
      <span class="tool-toggle-hint">{{ isOpen ? '收起' : '详情' }}</span>
      <Icon name="chevron" class="tool-toggle-chevron" :class="{ 'is-open': isOpen }" />
    </button>
    <ul v-show="isOpen" :id="listId" class="tool-list" aria-label="工具调用明细">
      <li
        v-for="(trace, index) in traces"
        :key="index + '-' + trace.name"
        class="tool-card"
        :class="{ 'is-error': trace.status === 'error' }"
      >
        <div class="tool-card-head">
          <span class="tool-card-icon" aria-hidden="true">
            <Icon :name="trace.status === 'error' ? 'alert' : 'check'" />
          </span>
          <span class="tool-card-name">{{ toolLabel(trace.name) }}</span>
          <span class="tool-card-status">{{ statusLabel(trace) }}</span>
        </div>
        <div v-if="trace.input" class="tool-card-row">
          <span class="tool-card-key">输入</span>
          <span class="tool-card-input">{{ trace.input }}</span>
        </div>
        <div class="tool-card-row">
          <span class="tool-card-key">结果</span>
          <span class="tool-card-output">{{ trace.output }}</span>
        </div>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.tool-activity {
  margin: 0 0 12px;
  border: var(--stroke) solid var(--border-soft);
  border-radius: var(--r-xl);
  background: var(--surface-raised);
  color: var(--text-soft);
  overflow: hidden;
  transition: border-color var(--dur-base) var(--ease), background var(--dur-base) var(--ease);
}
.tool-activity.is-waiting {
  border-color: var(--accent-line);
  background: linear-gradient(180deg, var(--accent-soft) 0%, var(--surface) 100%);
  box-shadow: inset 0 1px 0 var(--surface);
}
.tool-toggle {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  min-height: 46px;
  padding: 8px 10px;
  border: 0;
  background: transparent;
  color: inherit;
  font-family: var(--font);
  text-align: left;
  transition: background var(--dur-fast) var(--ease);
}
.tool-toggle:hover {
  background: var(--surface-chip-hover);
}
.tool-toggle:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}
.tool-activity-icon {
  display: grid;
  flex: none;
  place-items: center;
  width: 30px;
  height: 30px;
  border-radius: 10px;
  background: var(--surface-2);
  color: var(--muted);
}
.tool-activity-icon :deep(svg) {
  width: 15px;
  height: 15px;
}
.is-waiting .tool-activity-icon {
  background: var(--accent-soft);
  color: var(--accent);
}
.tool-activity-copy {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.tool-activity-title {
  color: var(--text-soft);
  font-size: var(--fs-base-l);
  font-weight: var(--fw-semibold);
  line-height: 1.4;
  overflow-wrap: anywhere;
}
.is-waiting .tool-activity-title {
  color: var(--accent);
}
.tool-activity-detail {
  color: var(--muted);
  font-size: var(--fs-sm);
  line-height: 1.45;
  overflow-wrap: anywhere;
}
.tool-dots {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin-left: 3px;
  vertical-align: middle;
}
.tool-dots i {
  display: block;
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: currentColor;
  opacity: 0.4;
  animation: tool-dot-bounce 1.2s ease-in-out infinite;
}
.tool-dots i:nth-child(2) {
  animation-delay: 0.16s;
}
.tool-dots i:nth-child(3) {
  animation-delay: 0.32s;
}
.tool-toggle-hint {
  flex: none;
  color: var(--muted);
  font-size: var(--fs-xs-l);
  font-weight: var(--fw-medium);
  line-height: 1.2;
}
.tool-toggle-chevron {
  flex: none;
  width: 12px;
  height: 12px;
  color: var(--muted);
  transition: transform var(--dur-base) var(--ease);
}
.tool-toggle-chevron.is-open {
  transform: rotate(180deg);
}
.tool-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 0;
  padding: 0 10px 10px;
  list-style: none;
}
.tool-card {
  min-width: 0;
  padding: 8px 9px 9px;
  border: var(--stroke) solid var(--border-soft);
  border-radius: var(--r-md);
  background: var(--surface);
}
.tool-card.is-error {
  border-color: var(--warn-line);
  background: var(--warn-soft);
}
.tool-card-head {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  margin-bottom: 5px;
}
.tool-card-icon {
  display: grid;
  flex: none;
  place-items: center;
  width: 18px;
  height: 18px;
  border-radius: 6px;
  background: var(--success-soft);
  color: var(--success);
}
.tool-card-icon :deep(svg) {
  width: 11px;
  height: 11px;
}
.tool-card.is-error .tool-card-icon {
  background: var(--warn-line);
  color: var(--warn);
}
.tool-card-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--text-soft);
  font-size: var(--fs-base);
  font-weight: var(--fw-semibold);
  line-height: 1.4;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.tool-card-status {
  flex: none;
  color: var(--muted);
  font-size: var(--fs-xs-l);
  line-height: 1.2;
}
.tool-card.is-error .tool-card-status {
  color: var(--warn);
}
.tool-card-row {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  min-width: 0;
  padding-top: 3px;
}
.tool-card-key {
  flex: none;
  width: 28px;
  color: var(--muted);
  font-size: var(--fs-xs-l);
  line-height: 1.55;
}
.tool-card-input,
.tool-card-output {
  flex: 1;
  max-height: 200px;
  min-width: 0;
  overflow: auto;
  overscroll-behavior: contain;
  color: var(--text-soft);
  font-size: var(--fs-sm);
  line-height: 1.55;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}
.tool-card-input {
  max-height: 84px;
  font-family: var(--font-mono);
  color: var(--muted);
}
@keyframes tool-dot-bounce {
  0%, 70%, 100% { opacity: 0.32; transform: translateY(0); }
  35% { opacity: 1; transform: translateY(-2px); }
}
@media (prefers-reduced-motion: reduce) {
  .tool-activity, .tool-toggle, .tool-toggle-chevron { transition: none; }
  .tool-dots i { animation: none; opacity: 0.62; }
}
</style>
