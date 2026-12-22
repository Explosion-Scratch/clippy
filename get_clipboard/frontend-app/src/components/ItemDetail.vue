<template>
  <div class="flex-[2] bg-white flex flex-col h-full overflow-hidden relative">
    <div v-if="!item" class="absolute inset-0 flex flex-col items-center justify-center text-gray-300 select-none">
      <PhMouseSimple :size="40" class="mb-3" />
      <p class="text-sm text-gray-400">Select an item to see it here</p>
    </div>

    <template v-else>
      <header class="px-4 py-3 border-b border-gray-200 flex-shrink-0 space-y-3">
        <div class="flex items-center gap-3">
          <button
            v-if="showBackButton"
            @click="$emit('back')"
            title="Back to the list"
            class="p-2 -ml-2 hover:bg-gray-100 rounded-lg text-gray-600"
          >
            <PhArrowLeft :size="18" />
          </button>
          <div class="min-w-0 flex-1">
            <h1 class="text-sm font-semibold text-gray-900">{{ editor ? `Editing ${typeLabel.toLowerCase()}` : typeLabel }}</h1>
            <div class="text-xs text-gray-500 truncate">
              <span :title="item.firstDate && `First copied ${formatDate(item.firstDate)}`">{{ formatDate(item.date) }}</span>
              · {{ formatBytes(item.size) }}
              <template v-if="item.copyCount > 1"> · copied {{ item.copyCount.toLocaleString() }} times</template>
              ·
              <button class="font-mono hover:text-gray-900 hover:underline" title="Copy the ID of this item" @click="copyText(item.id, 'ID copied')">
                {{ item.id.substring(0, 8) }}
              </button>
            </div>
          </div>

          <div v-if="isConfirmingDelete" class="flex items-center gap-2" @keydown.esc.stop="isConfirmingDelete = false">
            <span class="text-xs text-gray-700">Delete permanently?</span>
            <button class="action" @click="isConfirmingDelete = false">Cancel</button>
            <button ref="confirmButton" class="action danger" @click="confirmDelete">Delete</button>
          </div>
          <div v-else-if="!editor" class="flex items-center gap-2">
            <button class="action hover-danger" title="Delete this item from the history" @click="askDelete">
              <PhTrash :size="14" /> Delete
            </button>
            <button
              v-if="editFormat"
              class="action"
              title="Change the contents (or double-click them)"
              :disabled="isOpeningEditor"
              @click="startEdit"
            >
              <PhPencilSimple :size="14" /> Edit
            </button>
            <button class="action primary" title="Put this item on the clipboard with all its formats" @click="$emit('copy', item.id)">
              <PhCopy :size="14" /> Copy
            </button>
          </div>
        </div>

        <div v-if="tabs.length > 1" class="flex items-center gap-2">
          <span class="text-xs text-gray-500">{{ editor ? 'Edit' : 'View' }}</span>
          <SegmentedControl label="Format" :options="tabs" :value="activeTab" @select="activeTab = $event" />
          <button
            v-if="!editor && copyLabel && previewData.data[activeTab]?.text"
            class="ml-auto text-xs text-gray-500 hover:text-gray-900 hover:underline"
            @click="copyText(previewData.data[activeTab].text, `${FORMATS[activeTab].label} copied`)"
          >
            {{ copyLabel }}
          </button>
        </div>
      </header>

      <ItemEditor
        v-if="editor"
        :key="editor.id"
        :editor="editor"
        :format="activeTab"
        :is-saving="isSaving"
        @save="saveEdit"
        @cancel="editor = null"
      />

      <div v-else class="flex-1 min-h-0 relative">
        <div v-if="previewLoading" class="absolute inset-0 flex items-center justify-center">
          <div class="spinner w-6 h-6" />
        </div>
        <p v-else-if="error" class="absolute inset-0 flex items-center justify-center text-sm text-red-600 p-6 text-center">
          The preview could not be loaded: {{ error }}
        </p>
        <!-- Copied HTML must not get access to the API, so no allow-same-origin. -->
        <iframe
          v-if="previewData?.data[activeTab]"
          :key="`${item.id}-${activeTab}`"
          ref="previewFrame"
          :srcdoc="previewData.data[activeTab].html"
          title="Preview"
          class="w-full h-full border-none bg-white block"
          sandbox="allow-scripts"
        ></iframe>
      </div>
    </template>
  </div>
</template>

<script setup>
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { PhMouseSimple, PhCopy, PhTrash, PhArrowLeft, PhPencilSimple } from '@phosphor-icons/vue'
import ItemEditor from './ItemEditor.vue'
import SegmentedControl from './SegmentedControl.vue'
import { api, isAbort, itemPath } from '../utils/api'
import { formatBytes } from '../utils/format'
import { FORMATS, changedFormats } from '../utils/formats'

const TYPE_LABELS = { text: 'Text', image: 'Image', file: 'Files' }

const props = defineProps({
  item: Object,
  showBackButton: Boolean
})

const emit = defineEmits(['copy', 'delete', 'edited', 'toast', 'back'])

const previewData = ref(null)
const previewLoading = ref(false)
const activeTab = ref('')
const error = ref(null)
/**
 * The edit in progress: `{ id, formats, originals, drafts, removeOutdated }`.
 * `formats` lists every format of the item, the drafts only the editable ones.
 */
const editor = ref(null)
const isOpeningEditor = ref(false)
const isSaving = ref(false)
const isConfirmingDelete = ref(false)
const confirmButton = ref(null)
const previewFrame = ref(null)
/** Unsaved edits of items that are not shown at the moment, by id. */
const unsaved = new Map()
let previewRequest = null

const typeLabel = computed(() => TYPE_LABELS[props.item?.type] ?? 'Item')
const formatDate = (date) => new Date(date).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })

const tabs = computed(() => (previewData.value?.formatsOrder ?? []).map(id => ({
  value: id,
  label: FORMATS[id]?.label ?? id,
  title: editor.value && !(id in editor.value.drafts) ? 'This format can not be edited' : FORMATS[id]?.title,
  disabled: !!editor.value && !(id in editor.value.drafts)
})))
const copyLabel = computed(() => FORMATS[activeTab.value]?.copyLabel)

/** The format to edit. Rich text is edited through the plain text. */
const editFormat = computed(() => {
  if (!previewData.value) return null
  if (FORMATS[activeTab.value]?.isEditable) return activeTab.value
  const hasText = previewData.value.formatsOrder.includes('text')
  return activeTab.value === 'rtf' && hasText ? 'text' : null
})

const setAsideEditor = () => {
  if (editor.value && changedFormats(editor.value).length > 0) {
    unsaved.set(editor.value.id, editor.value)
    emit('toast', { title: 'Edit not saved yet', message: 'Open the item again to continue' })
  }
  editor.value = null
}

/** Aborting the previous request also stops the work in the API. */
const fetchPreview = async (id) => {
  previewRequest?.abort()
  setAsideEditor()
  isConfirmingDelete.value = false
  previewData.value = null
  activeTab.value = ''
  error.value = null
  previewLoading.value = !!id
  if (!id) return

  const request = new AbortController()
  previewRequest = request
  try {
    const data = await api(itemPath(id, 'preview'), { signal: request.signal })
    previewData.value = data
    activeTab.value = data.formatsOrder[0] ?? ''
    if (unsaved.has(id)) {
      const edit = unsaved.get(id)
      activeTab.value = changedFormats(edit)[0]
      editor.value = edit
      unsaved.delete(id)
    }
  } catch (err) {
    if (isAbort(err)) return
    console.error('Failed to load the preview:', err)
    error.value = err.message
  } finally {
    if (previewRequest === request) previewLoading.value = false
  }
}

watch(() => props.item?.id, fetchPreview, { immediate: true })

const copyText = async (text, title) => {
  try {
    await navigator.clipboard.writeText(text)
    emit('toast', { title })
  } catch (err) {
    emit('toast', { title: 'The content could not be copied', message: err.message, type: 'error' })
  }
}

const askDelete = async () => {
  isConfirmingDelete.value = true
  await nextTick()
  confirmButton.value?.focus()
}

const confirmDelete = () => {
  isConfirmingDelete.value = false
  emit('delete', props.item.id)
}

/** The preview only contains the beginning of long items. */
const startEdit = async () => {
  const format = editFormat.value
  if (!format || editor.value || isOpeningEditor.value) return
  const { id } = props.item
  isOpeningEditor.value = true
  try {
    const { formats } = await api(itemPath(id, 'data'))
    if (id !== props.item?.id) return
    const originals = Object.fromEntries(
      formats
        .filter(({ pluginId, data }) => FORMATS[pluginId]?.isEditable && typeof data === 'string')
        // A text field changes the line breaks, which is not an edit.
        .map(({ pluginId, data }) => [pluginId, data.replace(/\r\n?/g, '\n')])
    )
    if (!(format in originals)) throw new Error('This format can not be edited')
    isConfirmingDelete.value = false
    activeTab.value = format
    editor.value = {
      id,
      formats: formats.map(({ pluginId }) => pluginId),
      originals,
      drafts: { ...originals },
      removeOutdated: true
    }
  } catch (err) {
    emit('toast', { title: 'The item could not be opened', message: err.message, type: 'error' })
  } finally {
    isOpeningEditor.value = false
  }
}

const saveEdit = async ({ formats, keepOriginal }) => {
  const { id } = editor.value
  isSaving.value = true
  try {
    const edited = await api(itemPath(id), { method: 'PATCH', json: { formats, keepOriginal } })
    unsaved.delete(id)
    emit('toast', keepOriginal
      ? { title: 'Saved as a new item', message: 'The original was not changed' }
      : { title: 'Saved' })
    // Another item may have been opened in the meantime.
    if (props.item?.id !== id) return
    editor.value = null
    emit('edited', edited)
  } catch (err) {
    console.error('Failed to save the edit:', err)
    emit('toast', { title: 'The changes could not be saved', message: err.message, type: 'error' })
  } finally {
    isSaving.value = false
  }
}

const handleMessage = (event) => {
  if (!previewFrame.value || event.source !== previewFrame.value.contentWindow) return
  const { type, text, toast } = event.data ?? {}
  if (type === 'copy') copyText(String(text), 'Copied')
  // Copying shows its own message.
  if (type === 'toast' && toast?.type !== 'success') {
    emit('toast', { title: String(toast?.message ?? toast), type: toast?.type })
  }
  if (type === 'edit') startEdit()
}

/** The browser asks before it closes the page with unsaved edits. */
const handleUnload = (event) => {
  const isDirty = editor.value && changedFormats(editor.value).length > 0
  if (isDirty || unsaved.size > 0) event.preventDefault()
}

onMounted(() => {
  window.addEventListener('message', handleMessage)
  window.addEventListener('beforeunload', handleUnload)
})

onUnmounted(() => {
  window.removeEventListener('message', handleMessage)
  window.removeEventListener('beforeunload', handleUnload)
  previewRequest?.abort()
})
</script>

<style scoped>
.spinner {
  border: 2px solid rgba(0, 0, 0, 0.1);
  border-left-color: #80736b;
  border-radius: 50%;
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}
</style>
