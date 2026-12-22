export function formatBytes(bytes) {
  const units = ['B', 'KB', 'MB', 'GB']
  let size = bytes || 0
  let unit = 0
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024
    unit++
  }
  return `${parseFloat(size.toFixed(1))} ${units[unit]}`
}
