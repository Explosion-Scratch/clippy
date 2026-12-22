<template>
  <section>
    <div class="flex items-center gap-2 h-7 text-xs">
      <h4 class="font-medium text-gray-700">{{ title }}</h4>
      <span v-if="hovered !== null" class="text-gray-500 truncate tabular-nums">
        {{ names[hovered] }} · {{ values[hovered].toLocaleString() }}
      </span>
      <button
        v-else-if="selection"
        class="flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-blue-50 text-blue-700 hover:bg-blue-100"
        title="Clear this selection"
        @click="$emit('select', null)"
      >
        {{ selectionLabel }} <PhX :size="10" weight="bold" />
      </button>
      <div class="ml-auto flex items-center gap-2"><slot /></div>
    </div>

    <div
      class="relative touch-none cursor-crosshair border-b border-gray-200 rounded-t focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500"
      :class="height"
      tabindex="0"
      role="slider"
      :aria-label="`${title}. Use the arrow keys to select, with Shift for a range.`"
      :aria-valuemin="0"
      :aria-valuemax="values.length - 1"
      :aria-valuenow="selection?.[1] ?? 0"
      :aria-valuetext="selection ? selectionLabel : 'Nothing selected'"
      @pointerdown="startDrag"
      @pointermove="movePointer"
      @pointerup="endDrag"
      @pointercancel="anchor = null"
      @pointerleave="hovered = null"
      @keydown="handleKey"
    >
      <div v-if="selection" class="absolute inset-y-0 bg-blue-500/10" :style="band(selection)" />
      <div v-if="hovered !== null" class="absolute inset-y-0 bg-gray-500/10" :style="band([hovered, hovered])" />
      <svg
        class="absolute inset-0 w-full h-full"
        :viewBox="`0 0 ${Math.max(values.length, 1)} 100`"
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        <path :d="paths.rest" class="fill-gray-300" />
        <path :d="paths.selected" class="fill-blue-500" />
      </svg>
    </div>

    <div class="relative h-5 text-[10px] text-gray-400 select-none">
      <span
        v-for="tick in ticks"
        :key="tick.index"
        class="absolute top-1 -translate-x-1/2 whitespace-nowrap"
        :style="{ left: `${(tick.index + 0.5) / values.length * 100}%` }"
      >
        {{ tick.label }}
      </span>
    </div>
  </section>
</template>

<script setup>
import { computed, ref, watch } from 'vue'
import { PhX } from '@phosphor-icons/vue'

const props = defineProps({
  title: String,
  values: Array,
  /** What each bar stands for, shown while the pointer is over it. */
  names: Array,
  /** `{ index, label }` */
  ticks: Array,
  /** First and last selected bar, or null. */
  selection: Array,
  selectionLabel: String,
  height: { type: String, default: 'h-20' }
})

const emit = defineEmits(['select'])

/** Bars closer together than this have no gap. */
const MAX_BARS_WITH_GAP = 200
/** Keeps a single item visible next to a very busy day. */
const MIN_BAR_HEIGHT = 2

const hovered = ref(null)
/** Bar where the drag started. */
const anchor = ref(null)
let wasOnlySelected = false
let keyAnchor = 0
let keyHead = 0

const paths = computed(() => {
  const max = Math.max(...props.values, 1)
  const gap = props.values.length <= MAX_BARS_WITH_GAP ? 0.1 : 0
  const [first, last] = props.selection ?? [0, Infinity]
  const result = { selected: '', rest: '' }
  props.values.forEach((value, index) => {
    if (!value) return
    const top = 100 - Math.max(value / max * 96, MIN_BAR_HEIGHT)
    const key = index >= first && index <= last ? 'selected' : 'rest'
    result[key] += `M${index + gap} 100V${top.toFixed(2)}H${index + 1 - gap}V100Z`
  })
  return result
})

const band = ([first, last]) => ({
  left: `${first / props.values.length * 100}%`,
  width: `${(last - first + 1) / props.values.length * 100}%`
})

const clampIndex = (index) => Math.min(Math.max(index, 0), props.values.length - 1)

const indexAt = (event) => {
  const { left, width } = event.currentTarget.getBoundingClientRect()
  return clampIndex(Math.floor((event.clientX - left) / width * props.values.length))
}

const select = (a, b) => {
  const next = [Math.min(a, b), Math.max(a, b)]
  if (next[0] === props.selection?.[0] && next[1] === props.selection?.[1]) return
  emit('select', next)
}

const startDrag = (event) => {
  if (event.button !== 0 || props.values.length === 0) return
  event.currentTarget.setPointerCapture(event.pointerId)
  const index = indexAt(event)
  wasOnlySelected = props.selection?.[0] === index && props.selection[1] === index
  anchor.value = index
  select(index, index)
}

const movePointer = (event) => {
  if (props.values.length === 0) return
  const index = indexAt(event)
  hovered.value = anchor.value === null ? index : null
  if (anchor.value === null) return
  if (index !== anchor.value) wasOnlySelected = false
  select(anchor.value, index)
}

/** Clicking the only selected bar again clears the selection. */
const endDrag = () => {
  if (anchor.value !== null && wasOnlySelected) emit('select', null)
  anchor.value = null
}

const handleKey = (event) => {
  if (event.key === 'Escape' && props.selection) {
    // Otherwise it would close the statistics.
    event.stopPropagation()
    emit('select', null)
    return
  }
  const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key]
  if (!step || props.values.length === 0) return
  event.preventDefault()
  if (!props.selection) {
    keyAnchor = keyHead = step > 0 ? 0 : props.values.length - 1
  } else {
    if (!props.selection.includes(keyHead)) [keyAnchor, keyHead] = props.selection
    keyHead = clampIndex(keyHead + step)
    if (!event.shiftKey) keyAnchor = keyHead
  }
  select(keyAnchor, keyHead)
}

watch(() => props.values.length, () => { hovered.value = null })
</script>
