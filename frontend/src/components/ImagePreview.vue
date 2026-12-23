<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { state, closeImagePreview, copyPreviewImage, savePreviewImage } from '../store/ai'
import Icon from './Icon.vue'

const MIN_ZOOM = 0.25
const MAX_ZOOM = 8
const ZOOM_STEP = 1.25

const stage = ref<HTMLElement | null>(null)
const zoom = ref(1)
const tx = ref(0)
const ty = ref(0)
const dragging = ref(false)
const decoded = ref(false)
const imageFailed = ref(false)
let drag: { pointerId: number; startX: number; startY: number; startTx: number; startTy: number } | null = null

const loading = computed(() => state.imagePreview?.loading ?? false)
const src = computed(() => state.imagePreview?.src ?? '')
const errorText = computed(() => {
  if (state.imagePreview?.error) return state.imagePreview.error
  if (imageFailed.value) return '图片加载失败'
  return ''
})
const ready = computed(() => !!src.value && !loading.value && !errorText.value && decoded.value)
const showLoading = computed(() => loading.value || (!decoded.value && !errorText.value))
const canZoomOut = computed(() => ready.value && zoom.value > MIN_ZOOM + 0.001)
const canZoomIn = computed(() => ready.value && zoom.value < MAX_ZOOM - 0.001)
const zoomPercent = computed(() => Math.round(zoom.value * 100))
const imageStyle = computed(() => ({
  transform: `translate(${tx.value}px, ${ty.value}px) scale(${zoom.value})`,
}))

watch(
  () => state.imagePreview?.src,
  () => {
    decoded.value = false
    imageFailed.value = false
    zoom.value = 1
    tx.value = 0
    ty.value = 0
    dragging.value = false
    drag = null
  },
)

function resetView(): void {
  zoom.value = 1
  tx.value = 0
  ty.value = 0
}

function applyZoom(next: number, pivotX = 0, pivotY = 0): void {
  const clamped = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, next))
  if (Math.abs(clamped - zoom.value) < 0.0001) return
  const ratio = clamped / zoom.value
  tx.value = pivotX - (pivotX - tx.value) * ratio
  ty.value = pivotY - (pivotY - ty.value) * ratio
  zoom.value = clamped
}

function zoomIn(): void {
  if (!ready.value) return
  applyZoom(zoom.value * ZOOM_STEP)
}

function zoomOut(): void {
  if (!ready.value) return
  applyZoom(zoom.value / ZOOM_STEP)
}

function onWheel(event: WheelEvent): void {
  if (!ready.value) return
  const el = stage.value
  if (!el) return
  const rect = el.getBoundingClientRect()
  const pivotX = event.clientX - (rect.left + rect.width / 2)
  const pivotY = event.clientY - (rect.top + rect.height / 2)
  const delta = Math.max(-240, Math.min(240, event.deltaY))
  applyZoom(zoom.value * Math.exp(-delta * 0.002), pivotX, pivotY)
}

function onPointerDown(event: PointerEvent): void {
  if (!ready.value || event.button !== 0) return
  const el = event.currentTarget as HTMLElement | null
  if (!el) return
  el.setPointerCapture(event.pointerId)
  drag = {
    pointerId: event.pointerId,
    startX: event.clientX,
    startY: event.clientY,
    startTx: tx.value,
    startTy: ty.value,
  }
  dragging.value = true
  event.preventDefault()
}

function onPointerMove(event: PointerEvent): void {
  if (!drag || drag.pointerId !== event.pointerId) return
  tx.value = drag.startTx + event.clientX - drag.startX
  ty.value = drag.startTy + event.clientY - drag.startY
}

function endDrag(event: PointerEvent): void {
  if (!drag || drag.pointerId !== event.pointerId) return
  const el = event.currentTarget as HTMLElement | null
  if (el?.hasPointerCapture(event.pointerId)) el.releasePointerCapture(event.pointerId)
  drag = null
  dragging.value = false
}

function onDoubleClick(): void {
  if (!ready.value) return
  resetView()
}

function onImageLoad(): void {
  decoded.value = true
  imageFailed.value = false
}

function onImageError(): void {
  decoded.value = false
  imageFailed.value = true
  drag = null
  dragging.value = false
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape' || !state.imagePreview) return
  event.preventDefault()
  event.stopImmediatePropagation()
  closeImagePreview()
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown, true)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown, true)
})
</script>

<template>
  <div
    v-if="state.imagePreview"
    class="image-preview"
    role="dialog"
    aria-modal="true"
    aria-label="图片预览"
    @click.self="closeImagePreview"
  >
    <div class="image-preview-toolbar" role="toolbar" aria-label="图片预览工具栏">
      <button
        class="icon-btn sm"
        type="button"
        title="缩小"
        aria-label="缩小"
        :disabled="!canZoomOut"
        @click="zoomOut"
      >
        <Icon name="zoomOut" />
      </button>
      <span class="image-preview-zoom" aria-label="缩放比例">{{ zoomPercent }}%</span>
      <button
        class="icon-btn sm"
        type="button"
        title="放大"
        aria-label="放大"
        :disabled="!canZoomIn"
        @click="zoomIn"
      >
        <Icon name="zoomIn" />
      </button>
      <span class="image-preview-spacer"></span>
      <button
        class="icon-btn sm"
        type="button"
        title="复制图片"
        aria-label="复制图片"
        :disabled="!ready"
        @click="copyPreviewImage"
      >
        <Icon name="copy" />
      </button>
      <button
        class="icon-btn sm"
        type="button"
        title="另存为"
        aria-label="另存为"
        :disabled="!ready"
        @click="savePreviewImage"
      >
        <Icon name="save" />
      </button>
      <button
        class="icon-btn sm"
        type="button"
        title="关闭预览"
        aria-label="关闭预览"
        @click="closeImagePreview"
      >
        <Icon name="close" />
      </button>
    </div>
    <div ref="stage" class="image-preview-stage" @click.self="closeImagePreview" @wheel.prevent="onWheel">
      <div v-if="showLoading" class="image-preview-state">正在加载原图…</div>
      <div v-else-if="errorText" class="image-preview-state is-error">{{ errorText }}</div>
      <img
        v-show="!loading && !errorText"
        class="image-preview-img"
        :class="{ 'is-dragging': dragging, 'is-loading': !decoded }"
        :src="src"
        alt="原图预览"
        draggable="false"
        :style="imageStyle"
        @load="onImageLoad"
        @error="onImageError"
        @pointerdown="onPointerDown"
        @pointermove="onPointerMove"
        @pointerup="endDrag"
        @pointercancel="endDrag"
        @dblclick="onDoubleClick"
      />
    </div>
  </div>
</template>

<style scoped>
.image-preview {
  position: absolute;
  inset: 0;
  z-index: 8;
  display: flex;
  flex-direction: column;
  background: rgba(8, 10, 14, 0.92);
}

.image-preview-toolbar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 8px 10px;
  background: var(--surface);
  border-bottom: var(--stroke) solid var(--border);
  color: var(--text);
}

.image-preview-zoom {
  min-width: 44px;
  text-align: center;
  font-family: var(--font-mono);
  font-size: var(--fs-xs-l);
  color: var(--text-soft);
  font-variant-numeric: tabular-nums;
}

.image-preview-spacer {
  flex: 1;
}

.image-preview-stage {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 12px;
  overflow: hidden;
  touch-action: none;
}

.image-preview-img {
  display: block;
  max-width: 100%;
  max-height: 100%;
  width: auto;
  height: auto;
  border-radius: var(--r-md);
  background: var(--surface);
  box-shadow: var(--shadow-window);
  transform-origin: center center;
  user-select: none;
  -webkit-user-drag: none;
  cursor: grab;
  transition: opacity 0.12s ease;
  will-change: transform;
}

.image-preview-img.is-loading {
  opacity: 0;
}

.image-preview-img.is-dragging {
  cursor: grabbing;
  transition: none;
}

.image-preview-state {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  text-align: center;
  color: var(--text-soft);
  font-size: var(--fs-sm);
  pointer-events: none;
}

.image-preview-state.is-error {
  color: var(--danger);
}
</style>
