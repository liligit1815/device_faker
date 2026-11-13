import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { execCommand } from '../utils/ksu'

export interface RuntimeStatus {
  version: number
  revision: string | null
  boot: string
  summary: { apps: number; templates: number }
  targets: Array<{
    target: string
    revision: string | null
    state: string
    inactive: string | null
    processes: Array<{
      pid: number
      property_failures: number | null
      global_requested: boolean
      start_ticks: number
      state: string
      registration: { hooks: number; failures: number; pending: number; google: string } | null
    }>
  }>
}

function parseStatus(text: string): RuntimeStatus {
  const result = JSON.parse(text) as RuntimeStatus
  const nullableString = (value: unknown) => value === null || typeof value === 'string'
  if (
    !result ||
    result.version !== 1 ||
    typeof result.boot !== 'string' ||
    !nullableString(result.revision) ||
    !Array.isArray(result.targets) ||
    !result.summary ||
    !Number.isSafeInteger(result.summary.apps) ||
    result.summary.apps !== result.targets.length ||
    !Number.isSafeInteger(result.summary.templates) ||
    result.summary.templates < 0 ||
    !result.targets.every(
      (target) =>
        target &&
        typeof target.target === 'string' &&
        typeof target.state === 'string' &&
        nullableString(target.revision) &&
        nullableString(target.inactive) &&
        Array.isArray(target.processes) &&
        target.processes.every(
          (process) =>
            process &&
            Number.isSafeInteger(process.pid) &&
            process.pid > 0 &&
            Number.isSafeInteger(process.start_ticks) &&
            process.start_ticks > 0 &&
            typeof process.state === 'string' &&
            typeof process.global_requested === 'boolean' &&
            (process.property_failures === null ||
              (Number.isSafeInteger(process.property_failures) &&
                process.property_failures >= 0)) &&
            (process.registration === null ||
              (process.registration &&
                typeof process.registration.google === 'string' &&
                ['hooks', 'failures', 'pending'].every((key) => {
                  const count = process.registration![key as 'hooks' | 'failures' | 'pending']
                  return Number.isSafeInteger(count) && count >= 0
                })))
        )
    )
  )
    throw new Error('diagnostics.invalid')
  return result
}

export function useRuntimeDiagnostics(options: {
  active: () => boolean
  revision: () => string | null | undefined
  busy: () => boolean
  preview: boolean
}) {
  const status = ref<RuntimeStatus | null>(null)
  const loading = ref(false)
  const error = ref('')
  const checkedAt = ref<number | null>(null)
  const mounted = ref(false)
  const foreground = ref(document.visibilityState !== 'hidden')
  const eligible = computed(
    () =>
      mounted.value && foreground.value && options.active() && !options.busy() && !options.preview
  )
  let generation = 0
  let pending = false
  let running = false
  let pollTimer: ReturnType<typeof setTimeout> | undefined
  let deadlineTimer: ReturnType<typeof setTimeout> | undefined
  let cancelWait: (() => void) | undefined

  function invalidate() {
    generation++
    clearTimeout(pollTimer)
    pollTimer = undefined
    pending = false
    status.value = null
    checkedAt.value = null
    error.value = ''
    loading.value = false
  }

  async function read() {
    if (running || !pending || !eligible.value) return
    running = true
    pending = false
    const request = generation
    try {
      // Bound the root command as well as the bridge wait. A late bridge callback
      // cannot publish after navigation, a save, timeout, or component disposal.
      const text = await Promise.race([
        execCommand(
          "/system/bin/timeout 8 '/data/adb/modules/device_faker_ext/bin/df_guardian' --status"
        ),
        new Promise<never>((_, reject) => {
          cancelWait = () => reject(new Error('diagnostics.timeout'))
          deadlineTimer = setTimeout(cancelWait, 10000)
        }),
      ])
      if (request !== generation || !eligible.value) return
      status.value = parseStatus(text)
      checkedAt.value = Date.now()
    } catch (e) {
      if (request === generation && eligible.value) {
        status.value = null
        error.value = e instanceof Error ? e.message : String(e)
      }
    } finally {
      clearTimeout(deadlineTimer)
      deadlineTimer = undefined
      cancelWait = undefined
      running = false
      if (pending && eligible.value) {
        void read()
      } else if (request === generation && eligible.value) {
        loading.value = false
        pollTimer = setTimeout(refresh, 3000)
      }
    }
  }

  function refresh() {
    invalidate()
    if (!eligible.value) return
    pending = true
    loading.value = true
    void read()
  }

  // This app retains ordinary page components, without KeepAlive activation.
  watch([eligible, options.revision], refresh, { flush: 'sync' })
  function suspend() {
    foreground.value = false
  }
  function resume() {
    if (document.visibilityState === 'hidden') return
    if (foreground.value) refresh()
    else foreground.value = true
  }
  function visibilityChanged() {
    if (document.visibilityState === 'hidden') suspend()
    else resume()
  }
  onMounted(() => {
    document.addEventListener('visibilitychange', visibilityChanged)
    window.addEventListener('blur', suspend)
    window.addEventListener('focus', resume)
    window.addEventListener('pagehide', suspend)
    window.addEventListener('pageshow', resume)
    mounted.value = true
  })
  onBeforeUnmount(() => {
    mounted.value = false
    invalidate()
    cancelWait?.()
    clearTimeout(deadlineTimer)
    document.removeEventListener('visibilitychange', visibilityChanged)
    window.removeEventListener('blur', suspend)
    window.removeEventListener('focus', resume)
    window.removeEventListener('pagehide', suspend)
    window.removeEventListener('pageshow', resume)
  })
  return { status, loading, error, checkedAt, refresh }
}
