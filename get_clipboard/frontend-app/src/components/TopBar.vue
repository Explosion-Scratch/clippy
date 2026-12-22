<template>
  <div class="border-b border-gray-200 bg-white z-10 shadow-sm">
    <div class="h-14 flex items-center px-4 gap-4">
      <button 
        v-if="showHamburger"
        @click="$emit('toggleSidebar')"
        class="md:hidden p-2 -ml-2 hover:bg-gray-100 rounded-lg text-gray-600"
      >
        <PhList :size="20" />
      </button>
      <div class="relative flex-1 group">
        <PhMagnifyingGlass 
          :size="18"
          class="absolute left-3 top-1/2 -translate-y-1/2 text-gray-400 group-focus-within:text-stone-500 transition-colors"
        />
        <input 
          ref="searchInputRef"
          :value="searchQuery"
          @input="$emit('update:searchQuery', $event.target.value)"
          type="text" 
          placeholder="Search items... (Press '/')" 
          class="w-full pl-10 pr-4 py-2 bg-stone-50 border-2 focus:bg-stone-100 hover:bg-stone-100 border-stone-300/30 rounded-lg text-sm outline-none transition-all"
        />
        <div v-if="isSearching" class="absolute right-3 top-1/2 -translate-y-1/2">
          <div class="spinner w-4 h-4" />
        </div>
      </div>
      
      <button 
        @click="$emit('refresh')"
        class="p-2 hover:bg-gray-100 rounded-lg transition-colors text-gray-600 hover:text-gray-900"
        title="Refresh"
      >
        <PhArrowsClockwise :size="20" />
      </button>
    </div>
    
    <div class="px-4 pt-3 pb-2 flex items-center gap-2 flex-wrap">
      <div class="flex items-center gap-2">
        <span class="text-xs text-gray-500">Show</span>
        <SegmentedControl
          label="Types to show"
          :options="typeOptions"
          :value="selectedTypes"
          @select="$emit('toggleType', $event)"
        />
      </div>

      <div class="flex items-center gap-2 ml-2">
        <span class="text-xs text-gray-500">Sort by</span>
        <SegmentedControl
          v-slot="{ option }"
          label="Sort by"
          :options="sortOptions"
          :value="sortBy"
          @select="$emit('sort', $event)"
        >
          <component
            :is="sortDirection === 'asc' ? PhCaretUp : PhCaretDown"
            v-if="sortBy === option.value"
            :size="10"
          />
        </SegmentedControl>
      </div>

      <div 
        v-if="selectedIds.size > 0" 
        class="flex items-center gap-3 ml-auto text-sm"
      >
        <span class="font-medium text-blue-700">{{ selectedIds.size }} selected</span>
        <button 
          @click="$emit('clear-selection')" 
          class="text-xs uppercase tracking-wide font-semibold text-blue-600 hover:text-blue-800"
        >
          Clear
        </button>
        <button 
          @click="$emit('delete-selected')" 
          class="text-xs uppercase tracking-wide font-semibold text-red-500 hover:text-red-600"
        >
          Delete
        </button>
      </div>
    </div>
  </div>
</template>

<script setup>
import { ref, computed } from 'vue'
import { PhMagnifyingGlass, PhArrowsClockwise, PhCaretUp, PhCaretDown, PhList } from '@phosphor-icons/vue'
import SegmentedControl from './SegmentedControl.vue'

const props = defineProps({
  searchQuery: String,
  isSearching: Boolean,
  sortBy: String,
  sortDirection: String,
  selectedTypes: Set,
  selectedIds: Set,
  showHamburger: Boolean
})

defineEmits(['update:searchQuery', 'refresh', 'sort', 'toggleType', 'toggleSidebar', 'clear-selection', 'delete-selected'])

const searchInputRef = ref(null)

const typeOptions = [
  { value: 'text', label: 'Text', title: 'Only show text items. Several types can be combined.' },
  { value: 'files', label: 'Files', title: 'Only show copied files. Several types can be combined.' },
  { value: 'image', label: 'Images', title: 'Only show images. Several types can be combined.' },
  { value: 'html', label: 'HTML', title: 'Only show items with HTML formatting. Several types can be combined.' }
]

const allSortOptions = [
  { value: 'relevance', label: 'Relevance', title: 'Best matches first. Click again to reverse.' },
  { value: 'date', label: 'Date', title: 'Last copied first. Click again to reverse.' },
  { value: 'copies', label: 'Copies', title: 'Most often copied first. Click again to reverse.' },
  { value: 'type', label: 'Type', title: 'Grouped by type. Click again to reverse.' }
]

const sortOptions = computed(() => {
  const hasSearch = !!props.searchQuery
  if (hasSearch) {
    return allSortOptions
  }
  return allSortOptions.filter(opt => opt.value !== 'relevance')
})

defineExpose({
  focusSearch: () => searchInputRef.value?.focus()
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

