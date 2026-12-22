/** Send a request to the API. Rejects with the message from the API. */
export async function api(path, { params, json, ...options } = {}) {
  const query = params ? `?${new URLSearchParams(params)}` : ''
  if (json !== undefined) {
    options.headers = { 'Content-Type': 'application/json' }
    options.body = JSON.stringify(json)
  }
  const response = await fetch(`${path}${query}`, options)
  if (!response.ok) {
    const { error } = await response.json().catch(() => ({}))
    throw new Error(error || `The request failed (${response.status})`)
  }
  return response.status === 204 ? null : response.json()
}

export const itemPath = (id, action = '') =>
  `/item/${encodeURIComponent(id)}${action && `/${action}`}`

/** Requests are aborted when they are replaced by newer ones. */
export const isAbort = (error) => error.name === 'AbortError'
