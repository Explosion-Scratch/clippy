<template>
  <div class="flex-1 min-h-0 flex flex-col">
    <div class="flex-1 min-h-0 flex flex-col md:flex-row">
      <textarea
        ref="input"
        :key="format"
        v-model="editor.drafts[format]"
        class="flex-1 min-h-0 min-w-0 p-6 font-mono text-xs leading-relaxed text-gray-900 resize-none outline-none"
        :class="isWrapped ? 'whitespace-pre-wrap break-words' : 'whitespace-pre overflow-x-auto'"
        :aria-label="`Edit ${FORMATS[format].label}`"
        :disabled="isSaving"
        spellcheck="false"
        autocapitalize="off"
        autocomplete="off"
        @keydown="handleKey"
      ></textarea>
      <!-- No scripts and no access to the API for copied markup. -->
      <iframe
        v-if="format === 'html'"
        :srcdoc="renderedHtml"
        title="Result"
        class="flex-1 min-h-0 min-w-0 bg-white border-t md:border-t-0 md:border-l border-gray-200"
        sandbox=""
      ></iframe>
    </div>

    <div class="border-t border-gray-200 px-4 py-2.5 flex items-center gap-x-4 gap-y-2 flex-wrap text-xs text-gray-500">
      <template v-if="isDiscarding">
        <span class="text-gray-900">Discard your changes?</span>
        <div class="ml-auto flex gap-2">
          <button class="action" @click="keepEditing">Keep editing</button>
          <button class="action danger" @click="$emit('cancel')">Discard</button>
        </div>
      </template>
      <template v-else>
        <span class="tabular-nums">{{ size }}</span>
        <label class="flex items-center gap-1.5 cursor-pointer">
          <input v-model="isWrapped" type="checkbox" class="accent-stone-700" /> Wrap lines
        </label>
        <label v-if="outdated.length > 0" class="flex items-center gap-1.5 cursor-pointer" :title="outdatedHint">
          <input v-model="editor.removeOutdated" type="checkbox" class="accent-stone-700" />
          Remove old {{ outdatedNames }} version
        </label>
        <span v-else-if="isPlainTextOutdated" title="Apps without formatting paste the plain text">
          Plain text stays as it was
        </span>
        <div class="ml-auto flex gap-2">
          <button class="action" :disabled="isSaving" title="Stop editing (Esc)" @click="cancel">Cancel</button>
          <button
            class="action"
            :disabled="!canSave"
            title="Keep the original and add your version as a new item"
            @click="save(true)"
          >
            Save as new
          </button>
          <button class="action primary" :disabled="!canSave" title="Replace the original with your version" @click="save(false)">
            {{ isSaving ? 'Saving…' : 'Save' }} <kbd class="font-sans opacity-60">⌘S</kbd>
          </button>
        </div>
      </template>
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { FORMATS, changedFormats } from '../utils/formats'

const RENDER_DELAY_MS = 200

const props = defineProps({
  /** `{ id, originals, drafts, formats, removeOutdated }`, see ItemDetail. */
  editor: Object,
  format: String,
  isSaving: Boolean
})

const emit = defineEmits(['save', 'cancel'])

const input = ref(null)
const isWrapped = ref(true)
const isDiscarding = ref(false)
const renderedHtml = ref('')
let renderTimer = null

const text = computed(() => props.editor.drafts[props.format])
const changed = computed(() => changedFormats(props.editor))
const canSave = computed(() => changed.value.length > 0 && !props.isSaving)

const size = computed(() => {
  const lines = text.value.split('\n').length
  return `${lines.toLocaleString()} ${lines === 1 ? 'line' : 'lines'}, ${text.value.length.toLocaleString()} characters`
})

/** Formatted versions that still contain the text from before the edit. */
const outdated = computed(() => {
  if (!changed.value.includes('text')) return []
  return props.editor.formats.filter(id => ['html', 'rtf'].includes(id) && !changed.value.includes(id))
})
const outdatedNames = computed(() => outdated.value.map(id => FORMATS[id].label).join(' and '))
const outdatedHint = computed(() =>
  `The ${outdatedNames.value} version still has the previous text, and most apps paste it instead of the plain text`
)
const isPlainTextOutdated = computed(() =>
  changed.value.length > 0 && props.editor.formats.includes('text') && !changed.value.includes('text')
)

const save = (keepOriginal) => {
  if (!canSave.value) return
  const formats = Object.fromEntries(changed.value.map(id => [id, props.editor.drafts[id]]))
  if (props.editor.removeOutdated) outdated.value.forEach(id => { formats[id] = null })
  emit('save', { formats, keepOriginal })
}

const cancel = () => {
  if (changed.value.length > 0) isDiscarding.value = true
  else emit('cancel')
}

const keepEditing = () => {
  isDiscarding.value = false
  input.value?.focus()
}

const handleKey = (event) => {
  if (event.isComposing) return
  const isCommand = event.metaKey || event.ctrlKey
  if (isCommand && (event.key === 's' || event.key === 'Enter')) {
    event.preventDefault()
    save(false)
  } else if (event.key === 'Escape') {
    event.stopPropagation()
    if (isDiscarding.value) keepEditing()
    else cancel()
  } else if (event.key === 'Tab' && !event.shiftKey && !isCommand && !event.altKey) {
    event.preventDefault()
    // Deprecated, but the only way to insert text that can be undone.
    document.execCommand('insertText', false, '\t')
  }
}

const focusStart = async () => {
  await nextTick()
  input.value?.focus()
  input.value?.setSelectionRange(0, 0)
}

const renderHtml = () => { renderedHtml.value = props.editor.drafts.html ?? '' }

watch(() => props.editor.drafts.html, () => {
  clearTimeout(renderTimer)
  renderTimer = setTimeout(renderHtml, RENDER_DELAY_MS)
})
watch(text, () => { isDiscarding.value = false })
watch(() => props.format, focusStart)

onMounted(() => {
  renderHtml()
  focusStart()
})
onUnmounted(() => clearTimeout(renderTimer))
</script>
