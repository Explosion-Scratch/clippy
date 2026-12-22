<template>
  <div class="fixed inset-0 bg-black/20 z-50 flex items-center justify-center backdrop-blur-sm" @click.self="$emit('close')">
    <div class="bg-white rounded-xl shadow-2xl w-[960px] max-w-[95vw] max-h-[90vh] overflow-hidden flex flex-col">
      <div class="p-5 border-b border-gray-100 flex justify-between items-center">
        <h3 class="font-semibold text-lg flex items-center gap-2">
          <PhChartLineUp :size="24" class="text-blue-600" />
          Statistics
          <span v-if="stats?.history.length" class="text-xs font-normal text-gray-400">
            since {{ formatDay(stats.history[0].date) }}
          </span>
        </h3>
        <button @click="$emit('close')" class="text-gray-400 hover:text-gray-600 p-1 rounded-lg hover:bg-gray-100 transition-colors">
          <PhX :size="20" />
        </button>
      </div>

      <div v-if="!stats" class="flex justify-center py-10"><div class="spinner w-8 h-8" /></div>

      <div v-else class="p-6 overflow-y-auto scrollbar-thin space-y-6">
        <div class="grid grid-cols-2 md:grid-cols-4 gap-3">
          <div v-for="card in cards" :key="card.label" class="p-3 rounded-xl border border-gray-200">
            <div class="text-xl font-bold text-gray-900 tabular-nums">{{ card.value }}</div>
            <div class="text-xs text-gray-500">{{ card.label }}</div>
            <div v-if="card.detail" class="text-[10px] text-gray-400">{{ card.detail }}</div>
          </div>
        </div>

        <section class="panel">
          <div class="flex items-center gap-4 flex-wrap mb-4">
            <h4 class="title mr-auto">New items</h4>
            <div v-for="group in switches" :key="group.name" class="flex gap-1">
              <button
                v-for="option in group.options"
                :key="option.value"
                class="px-2 py-1 text-xs rounded-md border"
                :class="group.value === option.value
                  ? 'bg-stone-500/10 text-black border-stone-500'
                  : 'bg-gray-100 text-gray-600 hover:bg-gray-200 border-transparent'"
                @click="group.select(option.value)"
              >
                {{ option.label }}
              </button>
            </div>
          </div>
          <div class="h-64"><canvas ref="historyCanvas" /></div>
          <p class="mt-3 text-xs text-gray-400 text-center">
            {{ rangeTotal.toLocaleString() }} new items in this period. Click a bar to list them.
          </p>
        </section>

        <section v-if="period" class="panel">
          <div class="flex justify-between items-center mb-2">
            <h4 class="title">{{ period.title }} · {{ period.total.toLocaleString() }} items</h4>
            <button @click="closePeriod" class="text-xs text-blue-500 hover:underline">Close</button>
          </div>
          <div class="max-h-80 overflow-y-auto scrollbar-thin">
            <button v-for="item in periodItems" :key="item.id" class="row" @click="openItem(item)">
              <component :is="icons[item.type] ?? PhCube" :size="16" class="text-gray-400 flex-shrink-0" />
              <span class="flex-1 truncate font-mono text-left">{{ item.summary || item.type }}</span>
              <span class="text-gray-400 tabular-nums">{{ formatBytes(item.size) }}</span>
            </button>
            <div v-if="loadingPeriod" class="flex justify-center py-3"><div class="spinner w-5 h-5" /></div>
            <button
              v-else-if="periodItems.length < period.total && !periodEnded"
              class="w-full py-2 text-xs text-blue-500 hover:underline"
              @click="loadPeriodItems"
            >
              Show more
            </button>
          </div>
        </section>

        <div class="grid md:grid-cols-2 gap-6">
          <section class="panel">
            <h4 class="title mb-3">Time of day</h4>
            <div class="h-40"><canvas ref="hourCanvas" /></div>
          </section>
          <section class="panel">
            <h4 class="title mb-3">Day of the week</h4>
            <div class="h-40"><canvas ref="weekdayCanvas" /></div>
          </section>
          <section v-for="list in lists" :key="list.title" class="panel min-w-0">
            <h4 class="title mb-2">{{ list.title }}</h4>
            <button v-for="item in list.items" :key="item.id" class="row" @click="openItem(item)">
              <component :is="icons[item.type] ?? PhCube" :size="16" class="text-gray-400 flex-shrink-0" />
              <span class="flex-1 truncate font-mono text-left">{{ item.summary || item.type }}</span>
              <span class="text-gray-400 tabular-nums">{{ list.value(item) }}</span>
            </button>
          </section>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { PhChartLineUp, PhX, PhTextT, PhImage, PhFile, PhCube } from '@phosphor-icons/vue'
import { Chart, BarController, BarElement, CategoryScale, Legend, LinearScale, Tooltip } from 'chart.js'
import { api, isAbort } from '../utils/api'
import { formatBytes } from '../utils/format'

Chart.register(BarController, BarElement, CategoryScale, Legend, LinearScale, Tooltip)

const PERIOD_PAGE = 100
const LIST_LENGTH = 8
const KINDS = [
  { id: 'text', label: 'Text', color: '#3b82f6' },
  { id: 'image', label: 'Images', color: '#10b981' },
  { id: 'file', label: 'Files', color: '#a855f7' },
  { id: 'other', label: 'Other', color: '#f59e0b' }
]
const RANGES = [
  { value: 30, label: '30 days' },
  { value: 90, label: '90 days' },
  { value: 365, label: '1 year' },
  { value: Infinity, label: 'All' }
]
const GROUPINGS = [
  { value: 'day', label: 'Day' },
  { value: 'week', label: 'Week' },
  { value: 'month', label: 'Month' }
]
const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
const icons = { text: PhTextT, image: PhImage, file: PhFile }

const props = defineProps({ stats: Object })
const emit = defineEmits(['close', 'load-item'])

const historyCanvas = ref(null)
const hourCanvas = ref(null)
const weekdayCanvas = ref(null)
const range = ref(Infinity)
/** Null follows the length of the range. */
const chosenGrouping = ref(null)
const period = ref(null)
const periodItems = ref([])
const periodEnded = ref(false)
const loadingPeriod = ref(false)
const charts = shallowRef([])
let periodRequest = null

// Noon, so the date does not depend on daylight saving time.
const toDate = (day) => new Date(`${day}T12:00:00`)
const formatDay = (day) => toDate(day).toLocaleDateString(undefined, { dateStyle: 'medium' })

const days = computed(() => props.stats.history.slice(-range.value))
const rangeTotal = computed(() => days.value.reduce((sum, day) => sum + day.total, 0))
const grouping = computed(() => {
  if (chosenGrouping.value) return chosenGrouping.value
  if (days.value.length <= 92) return 'day'
  return days.value.length <= 731 ? 'week' : 'month'
})

/** Key of the bar that a day belongs to. Weeks start on Monday. */
const barKey = (day) => {
  if (grouping.value === 'day') return day
  if (grouping.value === 'month') return day.slice(0, 7)
  const monday = toDate(day)
  monday.setDate(monday.getDate() - (monday.getDay() + 6) % 7)
  return monday.toLocaleDateString('sv')
}

const barTitle = (from, to) => {
  if (from === to) return formatDay(from)
  if (grouping.value === 'month') {
    return toDate(from).toLocaleDateString(undefined, { month: 'long', year: 'numeric' })
  }
  return `${formatDay(from)} – ${formatDay(to)}`
}

const bars = computed(() => {
  const groups = new Map()
  for (const day of days.value) {
    const key = barKey(day.date)
    if (!groups.has(key)) groups.set(key, { from: day.date, total: 0, text: 0, image: 0, file: 0, other: 0 })
    const bar = groups.get(key)
    bar.to = day.date
    bar.total += day.total
    KINDS.forEach(({ id }) => { bar[id] += day[id] })
  }
  return [...groups.values()].map(bar => ({ ...bar, title: barTitle(bar.from, bar.to) }))
})

const plural = (count, unit) => `${count.toLocaleString()} ${unit}${count === 1 ? '' : 's'}`

const cards = computed(() => {
  const { stats } = props
  return [
    { label: 'Items', value: stats.totalItems.toLocaleString() },
    { label: 'Times copied', value: stats.totalCopies.toLocaleString() },
    { label: 'Size', value: formatBytes(stats.totalSize) },
    { label: 'New items per day', value: stats.averagePerDay.toFixed(1) },
    {
      label: 'Busiest day',
      value: (stats.busiestDay?.total ?? 0).toLocaleString(),
      detail: stats.busiestDay && formatDay(stats.busiestDay.date)
    },
    { label: 'Active days', value: stats.activeDays.toLocaleString(), detail: `of ${plural(stats.history.length, 'day')}` },
    { label: 'Current streak', value: plural(stats.currentStreak, 'day') },
    { label: 'Longest streak', value: plural(stats.longestStreak, 'day') }
  ]
})

const lists = computed(() => [
  {
    title: 'Copied most often',
    items: props.stats.topCopied.slice(0, LIST_LENGTH),
    value: item => `${item.copyCount.toLocaleString()}×`
  },
  {
    title: 'Largest',
    items: props.stats.largest.slice(0, LIST_LENGTH),
    value: item => formatBytes(item.size)
  }
])

const switches = computed(() => [
  {
    name: 'range',
    options: RANGES,
    value: range.value,
    select: (value) => {
      range.value = value
      chosenGrouping.value = null
    }
  },
  {
    name: 'grouping',
    options: GROUPINGS,
    value: grouping.value,
    select: (value) => { chosenGrouping.value = value }
  }
])

const openItem = (item) => {
  emit('load-item', item.id)
  emit('close')
}

const closePeriod = () => {
  periodRequest?.abort()
  period.value = null
}

const openPeriod = (bar) => {
  periodRequest?.abort()
  period.value = bar
  periodItems.value = []
  periodEnded.value = false
  loadPeriodItems()
}

const loadPeriodItems = async () => {
  const request = new AbortController()
  periodRequest = request
  loadingPeriod.value = true
  try {
    const page = await api('/items', {
      params: {
        added_from: period.value.from,
        added_to: period.value.to,
        offset: periodItems.value.length,
        count: PERIOD_PAGE,
        compact: true
      },
      signal: request.signal
    })
    periodItems.value.push(...page)
    periodEnded.value = page.length < PERIOD_PAGE
  } catch (error) {
    if (isAbort(error)) return
    console.error('Failed to load the items:', error)
    periodEnded.value = true
  } finally {
    if (periodRequest === request) loadingPeriod.value = false
  }
}

const createBarChart = (canvas, options = {}) => new Chart(canvas, {
  type: 'bar',
  data: { labels: [], datasets: [] },
  options: {
    animation: false,
    responsive: true,
    maintainAspectRatio: false,
    interaction: { mode: 'index', intersect: false },
    plugins: { legend: { display: false } },
    scales: {
      x: { stacked: true, grid: { display: false }, ticks: { maxRotation: 0, autoSkipPadding: 12 } },
      y: { stacked: true, beginAtZero: true, ticks: { precision: 0 } }
    },
    ...options
  }
})

const updateCharts = () => {
  if (!props.stats || !historyCanvas.value) return
  if (charts.value.length === 0) {
    charts.value = [
      createBarChart(historyCanvas.value, {
        plugins: { legend: { position: 'bottom' } },
        onClick: (_, elements) => {
          const bar = bars.value[elements[0]?.index]
          if (bar?.total) openPeriod(bar)
        }
      }),
      createBarChart(hourCanvas.value),
      createBarChart(weekdayCanvas.value)
    ]
  }
  const { byHour, byWeekday } = props.stats
  const data = [
    {
      labels: bars.value.map(bar => bar.title),
      datasets: KINDS.map(({ id, label, color }) => ({
        label,
        data: bars.value.map(bar => bar[id]),
        backgroundColor: color
      }))
    },
    {
      labels: byHour.map((_, hour) => `${String(hour).padStart(2, '0')}:00`),
      datasets: [{ label: 'New items', data: byHour, backgroundColor: '#3b82f6' }]
    },
    {
      labels: WEEKDAYS,
      datasets: [{ label: 'New items', data: byWeekday, backgroundColor: '#3b82f6' }]
    }
  ]
  charts.value.forEach((chart, index) => {
    chart.data = data[index]
    chart.update()
  })
}

watch([() => props.stats, range, chosenGrouping], updateCharts, { flush: 'post' })
onMounted(updateCharts)

onUnmounted(() => {
  periodRequest?.abort()
  charts.value.forEach(chart => chart.destroy())
})
</script>

<style scoped>
.panel {
  @apply border border-gray-200 rounded-xl p-4;
}

.title {
  @apply text-sm font-medium text-gray-700;
}

.row {
  @apply w-full flex items-center gap-3 px-2 py-1.5 rounded-lg text-xs text-gray-700 hover:bg-gray-50;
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
