import { ref, watch, computed, onUnmounted } from 'vue'
import { api, isAbort, itemPath } from '../utils/api'

const PAGE_SIZE = 50
/** A silent refresh reloads what was already loaded, up to this many items. */
const MAX_REFRESH = 400
const SEARCH_DELAY_MS = 150
const RETRY_DELAY_MS = 2000
const TOAST_MS = 3000

export function useClipboard() {
  const items = ref([])
  const stats = ref(null)
  const selectedItem = ref(null)
  const loading = ref(false)
  const loadingMore = ref(false)
  const searchQuery = ref('')
  const isSearching = ref(false)
  const selectedTypes = ref(new Set())
  const sortBy = ref('date')
  const sortDirection = ref('desc')
  const connected = ref(true)
  const dataDir = ref('')
  const selectedIds = ref(new Set())
  const showStatsModal = ref(false)
  const showImportModal = ref(false)
  const showSettingsModal = ref(false)
  const toasts = ref([])

  let endReached = false
  let listRequest = null
  let searchTimeout = null
  let lastToastId = 0
  const lifetime = new AbortController()

  const showToast = (title, message = '', type = 'success') => {
    const id = ++lastToastId
    toasts.value.push({ id, title, message, type })
    setTimeout(() => {
      toasts.value = toasts.value.filter(t => t.id !== id)
    }, TOAST_MS)
  }

  const showError = (title, error) => {
    console.error(`${title}:`, error)
    showToast(title, error.message, 'error')
  }

  const fetchStats = async () => {
    try {
      stats.value = await api('/stats')
    } catch (error) {
      console.error('Failed to load the statistics:', error)
    }
  }

  const fetchDir = async () => {
    try {
      dataDir.value = (await api('/dir')).path
    } catch (error) {
      console.error('Failed to load the data directory:', error)
    }
  }

  const fetchPage = (offset, count, signal) => {
    const params = {
      offset,
      count,
      compact: true,
      sort: sortBy.value,
      order: sortDirection.value
    }
    if (searchQuery.value.trim()) params.query = searchQuery.value
    if (selectedTypes.value.size > 0) params.formats = [...selectedTypes.value].join(',')
    return api('/search', { params, signal })
  }

  /** Replaces the request that is running, so the list always fits the search. */
  const requestPage = async (offset, count) => {
    listRequest?.abort()
    const request = new AbortController()
    listRequest = request
    try {
      const page = await fetchPage(offset, count, request.signal)
      endReached = page.length < count
      return page
    } catch (error) {
      if (!isAbort(error)) showError('The items could not be loaded', error)
      return null
    } finally {
      if (listRequest === request) {
        listRequest = null
        loading.value = false
        loadingMore.value = false
        isSearching.value = false
      }
    }
  }

  const loadItems = async () => {
    loading.value = true
    loadingMore.value = false
    const page = await requestPage(0, PAGE_SIZE)
    if (page) items.value = page
  }

  /** Show changes without losing the scroll position. */
  const refreshItems = async () => {
    if (listRequest) return loadItems()
    const count = Math.min(Math.max(items.value.length, PAGE_SIZE), MAX_REFRESH)
    const page = await requestPage(0, count)
    if (page) items.value = page
  }

  const loadMore = async () => {
    if (listRequest || endReached) return
    loadingMore.value = true
    const page = await requestPage(items.value.length, PAGE_SIZE)
    if (!page) return
    // Items move when something is copied between two pages.
    const known = new Set(items.value.map(item => item.id))
    items.value = [...items.value, ...page.filter(item => !known.has(item.id))]
  }

  const loadItemById = async (id) => {
    try {
      const item = items.value.find(item => item.id === id)
      selectItem(item ?? (await api('/items', { params: { ids: id, compact: true } }))[0])
    } catch (error) {
      showError('The item could not be opened', error)
    }
  }

  const updateDataDir = async (mode, path) => {
    try {
      dataDir.value = (await api('/dir', { method: 'POST', json: { mode, path } })).path
      showToast('Data directory changed')
      showSettingsModal.value = false
      selectItem(null)
      refreshAll()
    } catch (error) {
      showError('The directory could not be changed', error)
    }
  }

  const selectItem = (item, event) => {
    if (!item) {
      selectedIds.value.clear()
      selectedItem.value = null
      return
    }
    if (event?.metaKey || event?.ctrlKey) {
      if (!selectedIds.value.delete(item.id)) selectedIds.value.add(item.id)
      return
    }
    if (event?.shiftKey && selectedItem.value) {
      const positions = [selectedItem.value.id, item.id]
        .map(id => items.value.findIndex(item => item.id === id))
      const start = Math.max(0, Math.min(...positions))
      items.value.slice(start, Math.max(...positions) + 1)
        .forEach(item => selectedIds.value.add(item.id))
      return
    }
    selectedIds.value.clear()
    selectedItem.value = item
  }

  const copyItem = async (id) => {
    try {
      await api(itemPath(id, 'copy'), { method: 'POST' })
      showToast('Copied', 'Item copied to clipboard')
    } catch (error) {
      showError('The item could not be copied', error)
    }
  }

  const deleteItems = async (ids) => {
    let deleted = 0
    try {
      for (const id of ids) {
        await api(itemPath(id), { method: 'DELETE' })
        deleted++
        items.value = items.value.filter(item => item.id !== id)
        selectedIds.value.delete(id)
        if (selectedItem.value?.id === id) selectedItem.value = null
      }
      showToast('Deleted', deleted === 1 ? '1 item removed' : `${deleted} items removed`)
    } catch (error) {
      showError('Not all items could be deleted', error)
    }
  }

  /** The button for this already asks for confirmation. */
  const deleteItem = (id) => deleteItems([id])

  const deleteSelected = () => {
    const ids = [...selectedIds.value]
    if (ids.length > 0 && confirm(`Permanently delete ${ids.length} items?`)) deleteItems(ids)
  }

  /** The edited version has a new id and replaces the original. */
  const showEditedItem = (item) => {
    selectedItem.value = item
    refreshItems()
  }

  const clearSelection = () => selectedIds.value.clear()

  const multiSelect = (ids) => ids.forEach(id => selectedIds.value.add(id))

  const handleScroll = ({ target }) => {
    if (target.scrollTop + target.clientHeight >= target.scrollHeight - 300) loadMore()
  }

  const toggleType = (type) => {
    if (!selectedTypes.value.delete(type)) selectedTypes.value.add(type)
    loadItems()
  }

  const currentFilter = computed(() => {
    if (selectedTypes.value.size === 0) return 'all'
    return selectedTypes.value.size === 1 ? [...selectedTypes.value][0] : 'multiple'
  })

  const setFilter = (filter) => {
    selectedTypes.value.clear()
    if (filter !== 'all') selectedTypes.value.add(filter)
    loadItems()
  }

  const setSortBy = (sort) => {
    const isDescending = sortBy.value === sort && sortDirection.value === 'desc'
    sortDirection.value = isDescending ? 'asc' : 'desc'
    sortBy.value = sort
    loadItems()
  }

  const refreshAll = () => {
    loadItems()
    fetchStats()
    fetchDir()
  }

  const handleImport = async (data) => {
    try {
      const { imported, errors } = await api('/import', { method: 'POST', json: { data } })
      showToast(
        `${imported} items imported`,
        errors > 0 ? `${errors} could not be imported` : '',
        errors > 0 ? 'error' : 'success'
      )
      showImportModal.value = false
    } catch (error) {
      showError('The import failed', error)
    }
  }

  const exportAll = async () => {
    try {
      const { data, recommendedFileName } = await api('/export')
      const url = URL.createObjectURL(new Blob([data], { type: 'application/json' }))
      const link = document.createElement('a')
      link.href = url
      link.download = recommendedFileName
      link.click()
      URL.revokeObjectURL(url)
      showToast('Exported', recommendedFileName)
    } catch (error) {
      showError('The export failed', error)
    }
  }

  const handleAction = (action) => {
    if (action === 'import') showImportModal.value = true
    if (action === 'export') exportAll()
    if (action === 'stats') showStatsModal.value = true
    if (action === 'settings') showSettingsModal.value = true
  }

  watch(searchQuery, (query) => {
    if (!query.trim() && sortBy.value === 'relevance') sortBy.value = 'date'
    isSearching.value = true
    clearTimeout(searchTimeout)
    searchTimeout = setTimeout(loadItems, SEARCH_DELAY_MS)
  })

  /** The API answers `/changes` as soon as something changed. */
  const followChanges = async () => {
    const { signal } = lifetime
    let since = null
    while (!signal.aborted) {
      try {
        const params = since === null ? {} : { since }
        const { revision } = await api('/changes', { params, signal })
        const isNew = since !== null && revision !== since
        if (isNew || !connected.value) {
          refreshItems()
          fetchStats()
        }
        since = revision
        connected.value = true
      } catch (error) {
        if (isAbort(error)) return
        connected.value = false
        await new Promise(resolve => setTimeout(resolve, RETRY_DELAY_MS))
      }
    }
  }

  /** Call this once the search and the filters are set. */
  const start = () => {
    clearTimeout(searchTimeout)
    refreshAll()
    followChanges()
  }

  onUnmounted(() => {
    lifetime.abort()
    listRequest?.abort()
    clearTimeout(searchTimeout)
  })

  return {
    items,
    stats,
    selectedItem,
    loading,
    loadingMore,
    searchQuery,
    isSearching,
    currentFilter,
    selectedTypes,
    sortBy,
    sortDirection,
    connected,
    dataDir,
    selectedIds,
    showStatsModal,
    showImportModal,
    showSettingsModal,
    toasts,
    start,
    selectItem,
    copyItem,
    deleteItem,
    deleteSelected,
    showEditedItem,
    clearSelection,
    multiSelect,
    handleScroll,
    toggleType,
    setFilter,
    setSortBy,
    refreshAll,
    loadItemById,
    handleImport,
    updateDataDir,
    handleAction,
    showToast
  }
}
