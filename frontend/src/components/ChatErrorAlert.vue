<script setup lang="ts">
import { computed } from 'vue'
import { state, runChatErrorAction } from '../store/ai'
import Icon from './Icon.vue'

const title = computed(() => {
  if (!state.chatError) return ''
  if (state.chatErrorKind === 'send') return '发送失败'
  if (state.chatError.action === '重新生成') return '回答中断'
  return '回答失败'
})

const actionLabel = computed(() => {
  if (!state.chatError?.action) return ''
  if (state.retryRemaining > 0) return state.retryRemaining + ' 秒后可重试'
  return state.chatError.action
})

const actionIcon = computed(() => {
  const action = state.chatError?.action ?? ''
  if (action.includes('停止')) return 'stop'
  if (action.includes('新会话')) return 'plus'
  if (action.includes('检查')) return 'settings'
  return 'refresh'
})
</script>

<template>
  <div v-if="state.chatError" class="alert" role="alert">
    <span class="alert-icon"><Icon name="alert" /></span>
    <div class="alert-main">
      <b>{{ title }}</b>
      <span>{{ state.chatError.message }}</span>
    </div>
    <button
      v-if="state.chatError.action"
      class="link-btn"
      type="button"
      :disabled="state.retryRemaining > 0"
      @click="runChatErrorAction"
    >
      <Icon :name="actionIcon" />{{ actionLabel }}
    </button>
  </div>
</template>
