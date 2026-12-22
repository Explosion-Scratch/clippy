<template>
  <div class="flex-[2] bg-white flex flex-col h-full overflow-hidden relative">
    <div v-if="!item" class="absolute inset-0 flex flex-col items-center justify-center text-gray-300 select-none">
      <PhMouseSimple :size="64" class="mb-4" />
      <p class="text-sm text-gray-400">Select an item to view details</p>
    </div>

    <div v-else class="flex flex-col h-full">
      <div class="px-6 py-4 border-b border-gray-200 bg-white flex-shrink-0">
        <div class="flex items-center justify-between mb-4">
          <div class="flex items-center gap-3">
            <button 
              v-if="showBackButton"
              @click="$emit('back')"
              class="p-2 -ml-2 hover:bg-gray-100 rounded-lg text-gray-600"
            >
              <PhArrowLeft :size="20" />
            </button>
            <div class="p-2 bg-gradient-to-br from-gray-100 to-gray-50 rounded-lg shadow-sm">
              <PhTextT v-if="item.type === 'text'" :size="24" />
              <PhImageIcon v-else-if="item.type === 'image'" :size="24" />
              <PhFileIcon v-else-if="item.type === 'file'" :size="24" />
              <PhCube v-else :size="24" />
            </div>
            <div>
              <h1 class="text-lg font-semibold text-gray-900 capitalize">
                {{ item.type }} Item
              </h1>
              <div class="text-xs text-gray-500 flex items-center gap-2 flex-wrap">
                <span>{{ new Date(item.date).toLocaleString() }}</span>
                <span v-if="item.firstDate">•</span>
                <span v-if="item.firstDate">First: {{ new Date(item.firstDate).toLocaleString() }}</span>
                <span>•</span>
                <span>{{ formatBytes(item.size) }}</span>
                <span v-if="item.copyCount">•</span>
                <span v-if="item.copyCount">{{ item.copyCount }} {{ item.copyCount === 1 ? 'copy' : 'copies' }}</span>
                <span>•</span>
                <span 
                  class="font-mono cursor-pointer hover:text-blue-500 hover:underline" 
                  @click.stop="copyTextWithToast(item.id)"
                  title="Click to copy hash"
                >
                  {{ item.id.substring(0, 8) }}
                </span>
              </div>
            </div>
          </div>
          <div class="flex items-center gap-2">
            <button 
              v-if="!isEditing && isEditable"
              @click="startEdit" 
              class="btn-icon bg-stone-500/10 hover:bg-stone-500/10 transition-colors duration-200 text-slate-900"
              title="Edit Item"
            >
              <PhPencil :size="18" />
            </button>
            <button 
              @click="$emit('copy', item.id)" 
              class="btn-icon bg-stone-500/10 hover:bg-stone-500/10 transition-colors duration-200 text-slate-900"
              title="Copy Item"
            >
              <PhCopy :size="18" />
            </button>
            <button 
              @click="$emit('delete', item.id)" 
              class="btn-icon bg-white border border-gray-200 hover:bg-red-50 hover:border-red-200 text-red-600"
              title="Delete Item"
            >
              <PhTrash :size="18" />
            </button>
          </div>
        </div>

        <div v-if="previewData?.formatsOrder?.length > 0" class="flex items-end gap-1 overflow-x-auto scrollbar-thin">
          <button 
            v-for="format in previewData.formatsOrder" 
            :key="format"
            @click="activeTab = format"
            class="px-4 py-2 text-xs font-medium rounded-t-lg border-t border-x transition-all capitalize"
            :class="activeTab === format 
              ? 'bg-white border-gray-200 text-gray-900 relative top-[1px] shadow-sm' 
              : 'border-transparent text-gray-500 hover:bg-gray-50'"
          >
            {{ format }}
          </button>
        </div>
      </div>

      <div class="flex-1 bg-gray-50 p-6 min-h-0 flex flex-col">
        <div class="flex-1 bg-white rounded-xl border border-gray-200 shadow-sm overflow-hidden flex flex-col max-w-4xl mx-auto w-full relative group">

          <div v-if="isEditing" class="flex-1 flex flex-col p-4">
            <textarea 
              v-model="editedText"
              class="flex-1 w-full p-3 border border-gray-200 rounded-lg font-mono text-sm resize-none focus:outline-none focus:ring-2 focus:ring-blue-500"
            ></textarea>
            <div class="flex justify-end gap-2 mt-4">
              <button @click="isEditing = false" class="px-4 py-2 text-sm bg-gray-100 rounded-lg hover:bg-gray-200">Cancel</button>
              <button @click="saveEdit" :disabled="isSaving" class="px-4 py-2 text-sm bg-blue-500 text-white rounded-lg hover:bg-blue-600">Save</button>
            </div>
          </div>

          <template v-else>
            <div class="flex-1 relative bg-white">
               <div v-if="previewLoading" class="absolute inset-0 flex items-center justify-center bg-white z-10">
                <div class="spinner w-8 h-8" />
              </div>
              
              <div v-if="error" class="absolute inset-0 flex items-center justify-center text-red-500 p-4 text-center">
                <p>Error loading preview: {{ error }}</p>
              </div>

              <!-- Copied HTML must not get access to the API, so no allow-same-origin. -->
              <iframe 
                v-if="previewData && activeTab && previewData.data[activeTab]"
                :key="`${item.id}-${activeTab}`"
                :srcdoc="previewData.data[activeTab].html"
                ref="previewFrame"
                class="w-full h-full border-none bg-white block" 
                sandbox="allow-scripts"
              ></iframe>
            </div>

            <div class="absolute right-4 top-4 opacity-0 group-hover:opacity-100 transition-opacity z-20">
              <button 
                @click="copyCurrentContent" 
                class="bg-white/90 border border-gray-200 shadow-sm px-3 py-1.5 rounded-lg text-xs hover:bg-gray-100 flex items-center gap-2 font-medium text-gray-700"
              >
                <PhCopy :size="14" /> 
                {{ activeTab === 'image' ? 'Copy Image' : 'Copy Content' }}
              </button>
            </div>
            
            <div class="bg-gray-50 border-t border-gray-100 px-4 py-2 text-[10px] text-gray-500 flex gap-4 font-mono flex-shrink-0">
              <div v-if="previewData?.kind">KIND: {{ previewData.kind }}</div>
              <div v-if="activeTab">FORMAT: {{ activeTab }}</div>
            </div>
          </template>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { ref, watch, onMounted, onUnmounted, computed } from 'vue'
import { PhMouseSimple, PhTextT, PhImage as PhImageIcon, PhFile as PhFileIcon, PhCube, PhCopy, PhTrash, PhArrowLeft, PhPencil } from '@phosphor-icons/vue'
import { api, isAbort, itemPath } from '../utils/api'
import { formatBytes } from '../utils/format'

const EDITABLE_FORMATS = ['text', 'html']

const props = defineProps({
  item: Object,
  showBackButton: Boolean
})

const emit = defineEmits(['copy', 'delete', 'edited', 'toast', 'back'])

const previewData = ref(null)
const previewLoading = ref(false)
const activeTab = ref('')
const error = ref(null)
const isEditing = ref(false)
const isSaving = ref(false)
const editedText = ref('')
const previewFrame = ref(null)
let previewRequest = null

const isEditable = computed(() =>
  !!previewData.value && EDITABLE_FORMATS.includes(activeTab.value)
)

/** Aborting the previous request also stops the work in the API. */
const fetchPreview = async (id) => {
  previewRequest?.abort()
  isEditing.value = false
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
  } catch (err) {
    if (isAbort(err)) return
    console.error('Failed to load the preview:', err)
    error.value = err.message
  } finally {
    if (previewRequest === request) previewLoading.value = false
  }
}

watch(() => props.item?.id, fetchPreview, { immediate: true })

const copyTextWithToast = async (text) => {
  try {
    await navigator.clipboard.writeText(text)
    emit('toast', { title: 'Copied', message: 'Content copied to clipboard' })
  } catch (err) {
    emit('toast', { title: 'The content could not be copied', message: err.message, type: 'error' })
  }
}

/** Copy one format. Images are copied as a whole item. */
const copyCurrentContent = () => {
  const text = previewData.value?.data?.[activeTab.value]?.text
  if (activeTab.value !== 'image' && text) {
    copyTextWithToast(text)
  } else {
    emit('copy', props.item.id)
  }
}

/** The preview only contains the beginning of long items. */
const startEdit = async () => {
  if (!isEditable.value || isEditing.value) return
  const { id } = props.item
  const format = activeTab.value
  try {
    const { formats } = await api(itemPath(id, 'data'))
    const content = formats.find(({ pluginId }) => pluginId === format)?.data
    if (id !== props.item?.id || format !== activeTab.value) return
    if (typeof content !== 'string') throw new Error('This format can not be edited')
    editedText.value = content
    isEditing.value = true
  } catch (err) {
    emit('toast', { title: 'The item could not be opened', message: err.message, type: 'error' })
  }
}

const saveEdit = async () => {
  isSaving.value = true
  try {
    const formats = { [activeTab.value]: editedText.value }
    const edited = await api(itemPath(props.item.id), { method: 'PATCH', json: { formats } })
    isEditing.value = false
    emit('toast', { title: 'Saved', message: 'The item was changed' })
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
  if (type === 'copy') copyTextWithToast(String(text))
  // Copying shows its own message.
  if (type === 'toast' && toast?.type !== 'success') {
    emit('toast', { title: String(toast?.message ?? toast), type: toast?.type })
  }
  if (type === 'edit') startEdit()
}

onMounted(() => window.addEventListener('message', handleMessage))

onUnmounted(() => {
  window.removeEventListener('message', handleMessage)
  previewRequest?.abort()
})
</script>

<style scoped>
.btn-icon {
  @apply p-2 rounded-lg transition-all flex items-center justify-center shadow-sm;
}

.btn-icon:hover {
  transform: translateY(-1px);
}

.btn-icon:active {
  transform: translateY(0);
}

.spinner {
  border: 2px solid rgba(0, 0, 0, 0.1);
  border-left-color: #3b82f6;
  border-radius: 50%;
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}
</style>
