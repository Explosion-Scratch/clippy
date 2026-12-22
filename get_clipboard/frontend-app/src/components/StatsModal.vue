<template>
  <div class="fixed inset-0 bg-black/20 z-50 flex items-center justify-center backdrop-blur-sm" @click.self="$emit('close')">
    <div class="bg-white rounded-xl shadow-2xl w-[920px] max-w-[95vw] h-[90vh] overflow-hidden flex flex-col">
      <div class="px-6 pt-5 pb-3 flex items-start justify-between">
        <div>
          <h3 class="font-semibold text-gray-900">Statistics</h3>
          <p class="text-xs text-gray-500 mt-0.5">Click or drag across a chart to see what you copied then. Selections combine.</p>
        </div>
        <button @click="$emit('close')" title="Close" class="text-gray-400 hover:text-gray-600 p-1 -mr-1 rounded-lg hover:bg-gray-100">
          <PhX :size="18" />
        </button>
      </div>

      <div v-if="!stats" class="flex justify-center py-10"><div class="spinner w-6 h-6" /></div>

      <div v-else class="px-6 pb-6 overflow-y-auto scrollbar-thin flex-1">
        <div class="flex items-center justify-between gap-3 flex-wrap mb-4">
          <SegmentedControl label="Type" :options="kindOptions" :value="kind" @select="kind = $event" />
          <SegmentedControl label="Period" :options="RANGES" :value="zoom ? null : range" @select="setRange" />
        </div>

        <dl class="flex flex-wrap gap-x-8 gap-y-2 mb-3">
          <div v-for="figure in figures" :key="figure.label" :title="figure.title">
            <dd class="text-lg font-semibold text-gray-900 tabular-nums leading-tight">{{ figure.value }}</dd>
            <dt class="text-xs text-gray-500">{{ figure.label }}</dt>
          </div>
        </dl>

        <BrushChart
          title="Over time"
          height="h-32"
          :values="bars.map(bar => bar.total)"
          :names="bars.map(bar => formatDays(bar.from, bar.to))"
          :ticks="dayTicks"
          :selection="barSelection"
          :selection-label="selectedDays && formatDays(selectedDays.from, selectedDays.to)"
          @select="selectBars"
        >
          <button v-if="selectedDays" class="link" title="Show only the selected days in this chart" @click="zoomIn">Zoom in</button>
          <button v-if="zoom" class="link" @click="setRange(range)">Zoom out</button>
          <SegmentedControl label="One bar per" :options="GROUPINGS" :value="grouping" @select="grouping = $event" />
        </BrushChart>

        <div class="grid md:grid-cols-2 gap-x-8 mt-3">
          <BrushChart
            title="Time of day"
            :values="counts.byHour"
            :names="HOUR_NAMES"
            :ticks="HOUR_TICKS"
            :selection="hours"
            :selection-label="hours && `${pad(hours[0])}:00 – ${pad(hours[1])}:59`"
            @select="hours = $event"
          />
          <BrushChart
            title="Day of the week"
            :values="counts.byWeekday"
            :names="WEEKDAYS"
            :ticks="WEEKDAY_TICKS"
            :selection="weekdays"
            :selection-label="weekdays && [...new Set(weekdays)].map(day => WEEKDAYS[day]).join(' – ')"
            @select="weekdays = $event"
          />
        </div>

        <div class="flex items-center gap-3 mt-4 pb-2 border-b border-gray-100">
          <h4 class="text-xs font-medium text-gray-700 tabular-nums">{{ plural(counts.total, 'item') }}</h4>
          <button v-if="isFiltered" class="link" @click="clearAll">Clear filters</button>
          <SegmentedControl class="ml-auto" label="Sort" :options="SORTS" :value="sort" @select="sort = $event" />
        </div>
        <p v-if="listError" class="py-6 text-center text-xs text-red-600">The items could not be loaded: {{ listError }}</p>
        <p v-else-if="counts.total === 0" class="py-6 text-center text-xs text-gray-400">Nothing was copied here</p>
        <div v-else :class="{ 'opacity-50': loading }" class="transition-opacity">
          <button v-for="item in items" :key="item.id" class="row" title="Open this item" @click="openItem(item)">
            <component :is="ICONS[item.type] ?? PhCube" :size="15" class="text-gray-400 flex-shrink-0" />
            <span class="flex-1 truncate text-left">{{ item.summary || item.type }}</span>
            <span v-if="sort !== 'date'" class="tabular-nums text-gray-700">
              {{ sort === 'copies' ? `${(item.copyCount ?? 1).toLocaleString()}×` : formatBytes(item.size) }}
            </span>
            <span class="tabular-nums text-gray-400 w-36 text-right">{{ formatTime(item.firstDate ?? item.date) }}</span>
          </button>
          <button
            v-if="items.length > 0 && items.length < counts.total && !hasEnded"
            class="link w-full py-3"
            :disabled="loading"
            @click="loadItems(items.length)"
          >
            Show more
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { computed, onUnmounted, ref, watch } from 'vue'
import { PhX, PhTextT, PhImage, PhFile, PhCube } from '@phosphor-icons/vue'
import BrushChart from './BrushChart.vue'
import SegmentedControl from './SegmentedControl.vue'
import { api, isAbort } from '../utils/api'
import { formatBytes } from '../utils/format'

const PAGE_SIZE = 50
/** Wait for a pause while a selection is dragged. */
const LOAD_DELAY_MS = 150
const DAY_TICKS = 6

/** In the order of the counts in `stats.activity`. */
const KINDS = [
  { value: 'text', label: 'Text' },
  { value: 'image', label: 'Images' },
  { value: 'file', label: 'Files' },
  { value: 'other', label: 'Other' }
]
const RANGES = [
  { value: 30, label: '30 days' },
  { value: 90, label: '90 days' },
  { value: 365, label: 'Year' },
  { value: Infinity, label: 'All' }
]
const GROUPINGS = [
  { value: 'day', label: 'Day', title: 'One bar per day' },
  { value: 'week', label: 'Week', title: 'One bar per week' },
  { value: 'month', label: 'Month', title: 'One bar per month' }
]
const SORTS = [
  { value: 'date', label: 'Newest' },
  { value: 'copies', label: 'Most copied' },
  { value: 'size', label: 'Largest' }
]
const ICONS = { text: PhTextT, image: PhImage, file: PhFile }
const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
const WEEKDAY_TICKS = WEEKDAYS.map((label, index) => ({ index, label }))

const pad = (hour) => String(hour).padStart(2, '0')
const HOUR_NAMES = Array.from({ length: 24 }, (_, hour) => `${pad(hour)}:00 – ${pad(hour)}:59`)
const HOUR_TICKS = [0, 6, 12, 18, 23].map(index => ({ index, label: pad(index) }))

const props = defineProps({ stats: Object })
const emit = defineEmits(['close', 'load-item'])

const range = ref(Infinity)
const grouping = ref('day')
const kind = ref('all')
const sort = ref('date')
/** Days are kept as `{ from, to }` dates, so they survive other groupings. */
const zoom = ref(null)
const selectedDays = ref(null)
const hours = ref(null)
const weekdays = ref(null)

const items = ref([])
const loading = ref(false)
const hasEnded = ref(false)
const listError = ref(null)
let request = null
let loadTimer = null

// Noon, so the date does not depend on daylight saving time.
const toDate = (day) => new Date(`${day}T12:00:00`)
const dayFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' })
const timeFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })
const formatDays = (from, to) => dayFormat.formatRange(toDate(from), toDate(to))
const formatTime = (date) => timeFormat.format(new Date(date))
const plural = (count, unit) => `${count.toLocaleString()} ${unit}${count === 1 ? '' : 's'}`

const history = computed(() => props.stats?.history ?? [])
const dayWeekdays = computed(() => history.value.map(({ date }) => (toDate(date).getDay() + 6) % 7))

const isWithin = (value, span) => !span || (value >= span[0] && value <= span[1])

/** Positions in `history` of the first and last of these days. */
const toSpan = ({ from, to }) => {
  const first = history.value.findIndex(({ date }) => date >= from)
  return [
    first === -1 ? history.value.length : first,
    history.value.findLastIndex(({ date }) => date <= to)
  ]
}

/** The days that the chart shows. */
const shownSpan = computed(() => {
  if (zoom.value) return toSpan(zoom.value)
  const { length } = history.value
  return [Math.max(length - range.value, 0), length - 1]
})
const daySpan = computed(() => selectedDays.value ? toSpan(selectedDays.value) : shownSpan.value)

/** Every chart counts what the selections in the other charts leave. */
const counts = computed(() => {
  const result = {
    total: 0,
    byDay: history.value.map(() => 0),
    byHour: Array(24).fill(0),
    byWeekday: Array(7).fill(0),
    byKind: KINDS.map(() => 0)
  }
  const kindIndex = KINDS.findIndex(({ value }) => value === kind.value)
  for (const [day, hour, ...kinds] of props.stats?.activity ?? []) {
    const weekday = dayWeekdays.value[day]
    const isDay = isWithin(day, daySpan.value)
    const isHour = isWithin(hour, hours.value)
    const isWeekday = isWithin(weekday, weekdays.value)
    const count = kindIndex === -1 ? kinds.reduce((sum, n) => sum + n, 0) : kinds[kindIndex]
    if (isHour && isWeekday) result.byDay[day] += count
    if (isDay && isWeekday) result.byHour[hour] += count
    if (isDay && isHour) result.byWeekday[weekday] += count
    if (isDay && isHour && isWeekday) {
      result.total += count
      kinds.forEach((n, index) => { result.byKind[index] += n })
    }
  }
  return result
})

const kindOptions = computed(() => [
  { value: 'all', label: 'All types' },
  ...KINDS.map((option, index) => ({ ...option, detail: counts.value.byKind[index].toLocaleString() }))
])

/** Key of the bar that a day belongs to. Weeks start on Monday. */
const barKey = (index) => {
  const { date } = history.value[index]
  if (grouping.value === 'day') return date
  if (grouping.value === 'month') return date.slice(0, 7)
  const monday = toDate(date)
  monday.setDate(monday.getDate() - dayWeekdays.value[index])
  return monday.toLocaleDateString('sv')
}

const bars = computed(() => {
  const result = []
  let lastKey = null
  const [first, last] = shownSpan.value
  for (let index = first; index <= last; index++) {
    const key = barKey(index)
    const { date } = history.value[index]
    if (key !== lastKey) result.push({ from: date, to: date, total: 0 })
    lastKey = key
    const bar = result[result.length - 1]
    bar.to = date
    bar.total += counts.value.byDay[index]
  }
  return result
})

const barSelection = computed(() => {
  if (!selectedDays.value) return null
  const { from, to } = selectedDays.value
  const first = bars.value.findIndex(bar => bar.to >= from)
  const last = bars.value.findLastIndex(bar => bar.from <= to)
  return first === -1 || last < first ? null : [first, last]
})

const dayTicks = computed(() => {
  const { length } = bars.value
  const [first, last] = shownSpan.value
  const options = last - first > 300 ? { month: 'short', year: 'numeric' } : { month: 'short', day: 'numeric' }
  const amount = Math.min(length, DAY_TICKS)
  return Array.from({ length: amount }, (_, tick) => {
    const index = Math.floor((tick + 0.5) / amount * length)
    return { index, label: toDate(bars.value[index].from).toLocaleDateString(undefined, options) }
  })
})

const selectBars = (selection) => {
  selectedDays.value = selection && {
    from: bars.value[selection[0]].from,
    to: bars.value[selection[1]].to
  }
}

const setRange = (value) => {
  range.value = value
  zoom.value = null
  selectedDays.value = null
}

const zoomIn = () => {
  zoom.value = selectedDays.value
  selectedDays.value = null
}

const isFiltered = computed(() =>
  !!(selectedDays.value || zoom.value || hours.value || weekdays.value) ||
  kind.value !== 'all' || range.value !== Infinity
)

const clearAll = () => {
  setRange(Infinity)
  hours.value = null
  weekdays.value = null
  kind.value = 'all'
}

const figures = computed(() => {
  const { stats } = props
  const [first, last] = daySpan.value
  let days = 0
  let activeDays = 0
  let busiest = null
  for (let index = first; index <= last; index++) {
    if (!isWithin(dayWeekdays.value[index], weekdays.value)) continue
    const count = counts.value.byDay[index]
    days++
    if (count > 0) activeDays++
    if (count > (busiest?.count ?? 0)) busiest = { count, date: history.value[index].date }
  }
  const result = [
    { label: 'Items', value: counts.value.total.toLocaleString() },
    { label: 'Per day', value: (counts.value.total / Math.max(days, 1)).toFixed(1) },
    { label: `of ${plural(days, 'day')} active`, value: activeDays.toLocaleString() },
    {
      label: busiest ? `on ${formatDays(busiest.date, busiest.date)}` : 'Busiest day',
      value: (busiest?.count ?? 0).toLocaleString(),
      title: 'Busiest day'
    }
  ]
  // These are only known for the whole history.
  if (!isFiltered.value) {
    result.push(
      { label: 'Times copied', value: stats.totalCopies.toLocaleString() },
      { label: 'Stored', value: formatBytes(stats.totalSize) },
      {
        label: `Day streak, best ${stats.longestStreak.toLocaleString()}`,
        value: stats.currentStreak.toLocaleString(),
        title: 'Consecutive days with new items'
      }
    )
  }
  return result
})

const listParams = computed(() => {
  const params = { sort: sort.value, count: PAGE_SIZE, compact: true }
  const days = selectedDays.value ?? zoom.value
  if (days) {
    params.added_from = days.from
    params.added_to = days.to
  } else if (range.value !== Infinity && history.value.length > 0) {
    params.added_from = history.value[shownSpan.value[0]].date
  }
  if (hours.value) params.added_hours = hours.value.join('-')
  if (weekdays.value) params.added_weekdays = weekdays.value.map(day => day + 1).join('-')
  if (kind.value !== 'all') params.formats = kind.value
  return params
})

const loadItems = async (offset = 0) => {
  request?.abort()
  const current = new AbortController()
  request = current
  loading.value = true
  listError.value = null
  try {
    const page = await api('/items', { params: { ...listParams.value, offset }, signal: current.signal })
    items.value = offset === 0 ? page : [...items.value, ...page]
    hasEnded.value = page.length < PAGE_SIZE
  } catch (error) {
    if (!isAbort(error)) listError.value = error.message
  } finally {
    if (request === current) loading.value = false
  }
}

// The total also changes when something was copied or deleted.
watch(() => props.stats && JSON.stringify([listParams.value, counts.value.total]), (key) => {
  if (!key) return
  // A page of the previous selection must not arrive in between.
  request?.abort()
  loading.value = true
  clearTimeout(loadTimer)
  loadTimer = setTimeout(loadItems, LOAD_DELAY_MS)
}, { immediate: true })

const openItem = (item) => {
  emit('load-item', item.id)
  emit('close')
}

onUnmounted(() => {
  clearTimeout(loadTimer)
  request?.abort()
})
</script>

<style scoped>
.link {
  @apply text-xs text-blue-600 hover:underline;
}

.row {
  @apply w-full flex items-center gap-3 px-2 -mx-2 py-1.5 rounded-md text-xs text-gray-800 hover:bg-gray-50;
  width: calc(100% + 1rem);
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
