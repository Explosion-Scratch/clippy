<template>
  <div class="inline-flex p-0.5 gap-0.5 rounded-lg bg-stone-100" role="group" :aria-label="label">
    <button
      v-for="option in options"
      :key="option.value"
      type="button"
      class="px-2.5 py-1 text-xs font-medium rounded-md whitespace-nowrap flex items-center gap-1.5 transition-colors focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 disabled:opacity-40 disabled:cursor-not-allowed"
      :class="isActive(option.value) ? 'bg-white text-gray-900 shadow-sm' : 'text-gray-500 enabled:hover:text-gray-900'"
      :aria-pressed="isActive(option.value)"
      :title="option.title"
      :disabled="option.disabled"
      @click="$emit('select', option.value)"
    >
      {{ option.label }}
      <span v-if="option.detail" class="font-normal text-gray-400 tabular-nums">{{ option.detail }}</span>
      <slot :option="option" />
    </button>
  </div>
</template>

<script setup>
const props = defineProps({
  /** `{ value, label, title?, detail?, disabled? }` */
  options: Array,
  /** The active value, or a set of them. */
  value: [String, Number, Set],
  label: String
})

defineEmits(['select'])

const isActive = (value) =>
  props.value instanceof Set ? props.value.has(value) : props.value === value
</script>
