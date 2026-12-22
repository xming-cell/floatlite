<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import {
  state,
  setConfigBase,
  setConfigModel,
  setConfigContextLimit,
  saveConfig,
  runTest,
  runTestAction,
  runModelFetch,
  closeModelDialog,
  applyModelSelection,
  openKeyDialog,
  closeKeyDialog,
  applyKeyDialog,
  clearStoredKey,
  toggleKeyVisible,
  copyKey,
} from '../store/ai'
import Icon from './Icon.vue'

const baseInput = ref<HTMLInputElement | null>(null)
const modelInput = ref<HTMLInputElement | null>(null)
const modelSearchInput = ref<HTMLInputElement | null>(null)
const keyInput = ref<HTMLInputElement | null>(null)
const testRetryRemaining = ref(0)
let testTimer: number | null = null

const busy = computed(
  () => state.saving || state.testing || state.keyDialogOpen || state.modelLoading || state.modelDialogOpen,
)
const keyBusy = computed(() => state.keySaving || state.keyClearing)

const filteredModels = computed(() => {
  const query = state.modelQuery.trim().toLowerCase()
  if (!query) return state.modelOptions
  return state.modelOptions.filter((model) => model.toLowerCase().includes(query))
})

const testDetail = computed(() => {
  const result = state.testResult
  if (!result) return ''
  if (!result.ok) return result.message
  const parts: string[] = []
  if (result.model) parts.push('模型 ' + result.model)
  parts.push(result.latency_ms + ' ms')
  parts.push(result.https ? 'HTTPS' : '未使用 HTTPS')
  return parts.join(' · ')
})

const testActionLabel = computed(() => {
  const result = state.testResult
  if (!result?.action) return ''
  if (testRetryRemaining.value > 0 && result.action.includes('重试')) {
    return testRetryRemaining.value + ' 秒后可重试'
  }
  return result.action
})

const testActionIcon = computed(() => {
  const action = state.testResult?.action ?? ''
  if (action.includes('密钥')) return 'lock'
  if (action.includes('重试')) return 'refresh'
  return 'settings'
})

const statusText = computed(() => {
  if (state.testing) return '正在验证地址、密钥与模型名'
  if (state.testResult) {
    if (!state.testResult.ok) return '连接失败'
    return state.testResult.https ? '连接正常' : '连接正常（未使用 HTTPS）'
  }
  if (state.configDirty) return '有未保存的更改'
  return '尚未测试'
})

const statusDot = computed(() => {
  if (state.testing) return 'muted'
  if (state.testResult) {
    if (!state.testResult.ok) return 'danger'
    return state.testResult.https ? 'success' : 'warn'
  }
  if (state.configDirty) return 'warn'
  return 'muted'
})

function onBaseInput(event: Event): void {
  setConfigBase((event.target as HTMLInputElement).value)
}

function onModelInput(event: Event): void {
  setConfigModel((event.target as HTMLInputElement).value)
}

function onContextLimitInput(event: Event): void {
  setConfigContextLimit((event.target as HTMLInputElement).value)
}

const contextPresets = [
  { label: '8K', value: '8192' },
  { label: '32K', value: '32768' },
  { label: '64K', value: '65536' },
  { label: '128K', value: '131072' },
]

function onKeyInput(): void {
  if (state.keyError) state.keyError = ''
}

function clearTestTimer(): void {
  if (testTimer !== null) {
    window.clearInterval(testTimer)
    testTimer = null
  }
}

watch(
  () => state.testResult,
  (result) => {
    clearTestTimer()
    testRetryRemaining.value = 0
    const seconds = result?.retry_after_seconds ?? 0
    if (!result || result.ok || !result.action || seconds <= 0) return
    let remaining = Math.min(3600, seconds)
    testRetryRemaining.value = remaining
    testTimer = window.setInterval(() => {
      remaining -= 1
      testRetryRemaining.value = Math.max(0, remaining)
      if (remaining <= 0) clearTestTimer()
    }, 1000)
  },
)

watch(
  () => state.configFocusSeq,
  () => {
    void nextTick(() => {
      const target = !state.configBase.trim() ? baseInput.value : (modelInput.value ?? baseInput.value)
      target?.focus()
    })
  },
)

watch(
  () => [state.keyDialogOpen, state.keyLoading] as const,
  ([open, loading]) => {
  if (!open || loading) return
  void nextTick(() => keyInput.value?.focus())
  },
)

watch(
  () => state.modelDialogOpen,
  (open) => {
    if (open) void nextTick(() => modelSearchInput.value?.focus())
  },
)

watch(
  () => state.modelQuery,
  () => {
    if (state.modelSelected && !filteredModels.value.includes(state.modelSelected)) {
      state.modelSelected = ''
    }
  },
)

onBeforeUnmount(clearTestTimer)
</script>

<template>
  <div class="ai-body">
    <section>
      <div class="sec-label"><span>服务</span></div>
      <div class="card">
        <label class="form-field">
          <span class="form-label">接口类型</span>
          <span class="select-shell">
            <select class="input" aria-label="接口类型" disabled>
              <option>OpenAI 兼容（流式）</option>
            </select>
            <Icon name="chevron" />
          </span>
        </label>
        <label class="form-field">
          <span class="form-label">接口地址</span>
          <input
            ref="baseInput"
            class="input"
            type="url"
            placeholder="https://api.example.com/v1"
            aria-label="接口地址"
            spellcheck="false"
            autocomplete="off"
            :value="state.configBase"
            @input="onBaseInput"
            @keydown.enter.prevent="saveConfig"
          />
        </label>
        <div class="form-field">
          <div class="model-head">
            <label class="form-label" for="config-model">模型</label>
            <button
              class="btn secondary sm model-fetch"
              type="button"
              :disabled="busy"
              @click="runModelFetch"
            >
              <span v-if="state.modelLoading" class="spinner" aria-hidden="true"></span>
              <Icon v-else name="refresh" />
              {{ state.modelLoading ? '获取中…' : '获取模型列表' }}
            </button>
          </div>
          <input
            id="config-model"
            ref="modelInput"
            class="input model-input"
            type="text"
            placeholder="模型名称，例如 gpt-4.1-mini"
            aria-label="模型"
            spellcheck="false"
            autocomplete="off"
            :value="state.configModel"
            @input="onModelInput"
            @keydown.enter.prevent="saveConfig"
          />
          <span v-if="state.modelError" class="model-error" role="alert">
            <Icon name="alert" />{{ state.modelError }}
          </span>
        </div>
        <div class="form-field">
          <div class="context-head">
            <label class="form-label" for="config-context-limit">上下文上限（tokens，可选）</label>
            <div class="context-chips">
              <button
                v-for="preset in contextPresets"
                :key="preset.value"
                class="ctx-chip"
                :class="{ active: state.configContextLimit.trim() === preset.value }"
                type="button"
                @click="setConfigContextLimit(preset.value)"
              >
                {{ preset.label }}
              </button>
              <button
                v-if="state.configContextLimit.trim()"
                class="ctx-chip clear"
                type="button"
                @click="setConfigContextLimit('')"
              >
                清除
              </button>
            </div>
          </div>
          <input
            id="config-context-limit"
            class="input"
            type="text"
            inputmode="numeric"
            placeholder="留空则仅显示估算，不显示百分比"
            aria-label="上下文上限"
            spellcheck="false"
            autocomplete="off"
            :value="state.configContextLimit"
            @input="onContextLimitInput"
            @keydown.enter.prevent="saveConfig"
          />
          <span class="context-hint">用于对话页状态栏计算占用百分比；留空或清除则仅显示 token 估算。</span>
        </div>
      </div>
    </section>

    <section>
      <div class="sec-label"><span>凭据</span></div>
      <div class="card">
        <div class="set-row">
          <span class="set-icon" aria-hidden="true"><Icon name="lock" /></span>
          <div class="set-main">
            <div class="set-title">Windows 凭据管理器</div>
            <div class="set-sub">密钥仅由本地壳读写</div>
          </div>
          <span class="tag" :class="{ accent: state.hasKey }">{{ state.hasKey ? '已保存' : '未设置' }}</span>
        </div>
        <div class="ai-cred-foot">
          <span class="ai-hint">密钥只存凭据管理器；本页取回仅用于显示与复制，不进日志与历史。</span>
          <button class="btn sm secondary" type="button" :disabled="busy" @click="openKeyDialog">设置密钥…</button>
        </div>
      </div>
    </section>

    <div v-if="state.configError" class="alert" role="alert">
      <span class="alert-icon"><Icon name="alert" /></span>
      <div class="alert-main">
        <b>配置提示</b>
        <span>{{ state.configError }}</span>
      </div>
    </div>

    <div
      v-if="state.testResult"
      class="alert"
      :class="{ 'is-success': state.testResult.ok && state.testResult.https, 'is-warn': state.testResult.ok && !state.testResult.https }"
      role="status"
    >
      <span class="alert-icon"><Icon :name="state.testResult.ok ? 'check' : 'alert'" /></span>
      <div class="alert-main">
        <b>{{ state.testResult.ok ? '连接成功' : '连接失败' }}</b>
        <span>{{ testDetail }}</span>
      </div>
      <button
        v-if="state.testResult.action"
        class="link-btn"
        type="button"
        :disabled="state.testing || (testRetryRemaining > 0 && state.testResult.action.includes('重试'))"
        @click="runTestAction"
      >
        <Icon :name="testActionIcon" />{{ testActionLabel }}
      </button>
    </div>

    <div class="ai-actions">
      <button class="btn secondary" type="button" :disabled="busy" @click="runTest">
        <span v-if="state.testing" class="spinner" aria-hidden="true"></span>{{ state.testing ? '测试中…' : '测试连接' }}
      </button>
      <span class="ai-status">
        <span class="dot" :class="statusDot"></span>{{ statusText }}
      </span>
      <button class="btn primary" type="button" :disabled="busy" @click="saveConfig">
        <span v-if="state.saving" class="spinner" aria-hidden="true"></span>{{ state.saving ? '保存中…' : '保存' }}
      </button>
    </div>
  </div>

  <div
    v-if="state.keyDialogOpen"
    class="dialog-mask"
    role="dialog"
    aria-modal="true"
    aria-labelledby="key-dialog-title"
    @click.self="closeKeyDialog()"
  >
    <div class="dialog key-dialog">
      <div class="key-head">
        <h3 id="key-dialog-title">设置 API 密钥</h3>
        <button class="icon-btn xs" type="button" aria-label="关闭" title="关闭" :disabled="keyBusy" @click="closeKeyDialog()">
          <Icon name="close" />
        </button>
      </div>
      <p>密钥只写入 Windows 凭据管理器，不进入配置文件、历史、日志或仓库。本页按你的操作经本地壳取回，仅用于显示、显隐与复制。</p>

      <div v-if="state.keyLoading" class="key-loading">
        <span class="spinner" aria-hidden="true"></span>
        <span>正在读取已保存的密钥…</span>
      </div>
      <template v-else>
        <div class="key-field">
          <span class="form-label">API 密钥</span>
          <div class="key-input-wrap">
            <input
              ref="keyInput"
              v-model="state.keyDraft"
              class="input key-input"
              :type="state.keyVisible ? 'text' : 'password'"
              placeholder="粘贴 API 密钥"
              aria-label="API 密钥"
              autocomplete="off"
              spellcheck="false"
              @input="onKeyInput"
              @keydown.enter.prevent="applyKeyDialog"
            />
            <button
              class="icon-btn xs key-eye"
              type="button"
              :aria-label="state.keyVisible ? '隐藏密钥' : '显示密钥'"
              :title="state.keyVisible ? '隐藏密钥' : '显示密钥'"
              :disabled="keyBusy"
              @click="toggleKeyVisible"
            >
              <Icon :name="state.keyVisible ? 'eyeOff' : 'eye'" />
            </button>
            <button
              class="icon-btn xs key-copy"
              type="button"
              aria-label="复制密钥"
              title="复制密钥"
              :disabled="!state.keyDraft || keyBusy"
              @click="copyKey"
            >
              <Icon name="copy" />
            </button>
          </div>
          <span v-if="state.keyOriginal" class="key-note">已载入已保存的密钥，修改后保存将覆盖。</span>
        </div>
        <div v-if="state.keyError" class="alert key-error" role="alert">
          <span class="alert-icon"><Icon name="alert" /></span>
          <div class="alert-main"><b>密钥未保存</b><span>{{ state.keyError }}</span></div>
        </div>
        <div class="key-actions">
          <button
            v-if="state.hasKey"
            class="link-btn danger key-clear"
            type="button"
            :disabled="keyBusy"
            @click="clearStoredKey"
          >
            {{ state.keyClearing ? '清除中…' : state.keyClearArmed ? '确认清除已保存的密钥' : '清除已保存的密钥' }}
          </button>
          <span class="key-spacer"></span>
          <button class="btn ghost sm" type="button" :disabled="keyBusy" @click="closeKeyDialog()">取消</button>
          <button class="btn primary sm" type="button" :disabled="keyBusy || !state.keyDraft.trim()" @click="applyKeyDialog">
            <span v-if="state.keySaving" class="spinner" aria-hidden="true"></span>{{ state.keySaving ? '保存中…' : '保存密钥' }}
          </button>
        </div>
      </template>
    </div>
  </div>

  <div
    v-if="state.modelDialogOpen"
    class="dialog-mask"
    role="dialog"
    aria-modal="true"
    aria-labelledby="model-dialog-title"
    @click.self="closeModelDialog"
  >
    <div class="dialog model-dialog">
      <div class="model-dialog-head">
        <div>
          <h3 id="model-dialog-title">选择模型</h3>
          <p>从接口返回的模型列表中选择一个，搜索仅在已获取的模型内进行。</p>
        </div>
        <button class="icon-btn xs" type="button" aria-label="关闭" title="关闭" @click="closeModelDialog">
          <Icon name="close" />
        </button>
      </div>
      <label class="search-box model-search">
        <Icon name="search" />
        <input
          ref="modelSearchInput"
          v-model="state.modelQuery"
          class="input"
          type="search"
          placeholder="搜索模型…"
          aria-label="搜索模型"
          autocomplete="off"
          spellcheck="false"
          @keydown.enter.prevent="applyModelSelection"
          @keydown.esc.prevent.stop="closeModelDialog"
        />
      </label>
      <div class="model-meta">
        <span>共 {{ state.modelOptions.length }} 个模型</span>
        <span v-if="state.modelTruncated">仅显示前 {{ state.modelOptions.length }} 个</span>
      </div>
      <div class="model-list" role="listbox" aria-label="模型列表">
        <button
          v-for="model in filteredModels"
          :key="model"
          class="model-row"
          :class="{ selected: state.modelSelected === model }"
          type="button"
          role="option"
          :aria-selected="state.modelSelected === model"
          @click="state.modelSelected = model"
          @dblclick="applyModelSelection"
        >
          <span class="model-radio" aria-hidden="true"></span>
          <span class="model-name">{{ model }}</span>
          <span v-if="state.configModel.trim() === model" class="tag">当前</span>
        </button>
        <div v-if="filteredModels.length === 0" class="model-empty">没有匹配的模型</div>
      </div>
      <div class="dialog-actions model-actions">
        <button class="btn secondary sm" type="button" @click="closeModelDialog">取消</button>
        <button class="btn primary sm" type="button" :disabled="!state.modelSelected" @click="applyModelSelection">
          应用
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.ai-body {
  flex: 1;
  min-height: 0;
  padding: var(--sp-14) var(--sp-16) var(--sp-10);
  display: flex;
  flex-direction: column;
  gap: var(--sp-12);
  overflow-y: auto;
  overscroll-behavior: contain;
}
.ai-body::-webkit-scrollbar { width: 5px; }
.ai-body::-webkit-scrollbar-thumb { background: var(--surface-3); border-radius: 99px; }
.ai-cred-foot {
  display: flex;
  align-items: center;
  gap: var(--sp-10);
  padding: var(--sp-8) var(--sp-12) var(--sp-10);
  border-top: var(--stroke) solid var(--border-soft);
}
.ai-hint {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-xs-l);
  line-height: var(--lh-snug);
  color: var(--muted);
}
.ai-cred-foot .btn { flex: none; }
.ai-actions {
  margin-top: auto;
  display: flex;
  align-items: center;
  gap: var(--sp-8);
  flex: none;
}
.ai-actions .btn { flex: none; }
.ai-status {
  margin-right: auto;
  min-width: 0;
  display: inline-flex;
  align-items: center;
  gap: var(--sp-6);
  font-size: var(--fs-xs-l);
  line-height: var(--lh-snug);
  color: var(--muted);
}
.ai-status .dot { flex: none; }
.ai-body .alert { margin-bottom: 0; }
.ai-body .alert .alert-main span { overflow-wrap: anywhere; }
.model-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-8);
  margin-bottom: 5px;
}
.model-head .form-label { margin-bottom: 0; }
.model-fetch { flex: none; }
.model-fetch svg { width: 12px; height: 12px; }
.model-input { width: 100%; }
.model-error {
  display: flex;
  align-items: flex-start;
  gap: 5px;
  margin-top: 6px;
  font-size: var(--fs-xs-l);
  line-height: var(--lh-snug);
  color: var(--danger);
  overflow-wrap: anywhere;
}
.model-error svg { width: 12px; height: 12px; flex: none; margin-top: 2px; }
.context-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-8);
  margin-bottom: 5px;
  flex-wrap: wrap;
}
.context-head .form-label { margin-bottom: 0; }
.context-chips { display: inline-flex; align-items: center; gap: 4px; flex: none; }
.ctx-chip {
  padding: 2px 6px;
  border: var(--stroke) solid var(--border);
  border-radius: var(--r-pill);
  background: var(--surface-2);
  color: var(--muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs-l);
  line-height: 1.4;
}
.ctx-chip:hover { color: var(--text); border-color: var(--border-strong); }
.ctx-chip.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
}
.ctx-chip.clear { font-family: var(--font); color: var(--text-soft); }
.context-hint {
  display: block;
  margin-top: 5px;
  font-size: var(--fs-xs-l);
  line-height: var(--lh-snug);
  color: var(--muted);
}
.dialog-mask { overflow-y: auto; }
.key-dialog { max-height: 100%; overflow-y: auto; }
.key-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.key-head .icon-btn { flex: none; }
.key-dialog p { margin: 8px 0 12px; }
.key-loading {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 64px;
  font-size: var(--fs-sm-l);
  color: var(--muted);
}
.key-field { display: flex; flex-direction: column; gap: 6px; }
.key-input-wrap { position: relative; }
.key-input { width: 100%; height: 36px; padding-right: 66px; }
.key-input-wrap .icon-btn { position: absolute; top: 50%; transform: translateY(-50%); }
.key-eye { right: 34px; }
.key-copy { right: 5px; }
.key-note { font-size: var(--fs-xs-l); line-height: var(--lh-snug); color: var(--muted); }
.key-error { margin: 10px 0 0; }
.key-actions { display: flex; align-items: center; gap: 8px; margin-top: 14px; }
.key-clear { min-width: 0; font-size: var(--fs-xs-l); text-align: left; }
.key-spacer { flex: 1; }
.key-actions .btn { flex: none; }
.model-dialog {
  max-width: 340px;
  max-height: 100%;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.model-dialog-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 8px; }
.model-dialog-head .icon-btn { flex: none; }
.model-dialog-head p { margin: 6px 0 0; }
.model-search { flex: none; }
.model-search .input { height: 36px; }
.model-meta {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  font-size: var(--fs-xs-l);
  line-height: var(--lh-snug);
  color: var(--muted);
  flex: none;
}
.model-list {
  flex: 0 1 auto;
  min-height: 0;
  max-height: 240px;
  overflow-y: auto;
  overscroll-behavior: contain;
  padding: 4px;
  border: var(--stroke) solid var(--border-soft);
  border-radius: var(--r-lg);
  background: var(--surface-inset);
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.model-list::-webkit-scrollbar { width: 5px; }
.model-list::-webkit-scrollbar-thumb { background: var(--surface-3); border-radius: 99px; }
.model-row {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  flex: none;
  padding: 7px 8px;
  border: var(--stroke) solid transparent;
  border-radius: var(--r-md);
  background: transparent;
  color: var(--text);
  font-size: var(--fs-sm);
  line-height: var(--lh-snug);
  text-align: left;
  cursor: pointer;
}
.model-row:hover { background: var(--surface-2); }
.model-row.selected {
  background: var(--accent-soft);
  border-color: var(--accent);
}
.model-radio {
  width: 14px;
  height: 14px;
  flex: none;
  display: grid;
  place-items: center;
  border: var(--stroke-strong) solid var(--border-strong);
  border-radius: 50%;
  background: var(--surface);
}
.model-row.selected .model-radio { border-color: var(--accent); }
.model-row.selected .model-radio::after {
  content: '';
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--accent);
}
.model-name { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.model-empty {
  padding: var(--sp-16) var(--sp-8);
  font-size: var(--fs-sm);
  color: var(--muted);
  text-align: center;
}
.model-actions { margin-top: 0; flex: none; }
.model-actions .btn { flex: none; }
</style>
