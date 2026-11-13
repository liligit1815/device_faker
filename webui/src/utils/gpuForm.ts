import type { DeviceInfo } from '../types'

type Runtime = NonNullable<DeviceInfo['runtime']>
export interface GpuFormData {
  vendor: string
  renderer: string
  mode: string
  version: string
  extensionsEnabled: boolean
  extensionsText: string
}
const keys = ['gpu_vendor', 'gpu_renderer', 'gpu_capability_mode', 'gpu_version', 'gpu_extensions']

export function gpuToForm(runtime: Runtime = {}): GpuFormData {
  return {
    vendor: String(runtime.gpu_vendor ?? ''),
    renderer: String(runtime.gpu_renderer ?? ''),
    mode: String(runtime.gpu_capability_mode ?? 'preserve'),
    version: String(runtime.gpu_version ?? ''),
    extensionsEnabled: Array.isArray(runtime.gpu_extensions),
    extensionsText: Array.isArray(runtime.gpu_extensions) ? runtime.gpu_extensions.join('\n') : '',
  }
}

function extensions(form: GpuFormData): string[] {
  return form.extensionsText.trim() ? form.extensionsText.trim().split(/\s+/u) : []
}

export function gpuFormError(form: GpuFormData): string | undefined {
  if (!['preserve', 'filter', 'experimental'].includes(form.mode)) return 'mode_invalid'
  const encoder = new TextEncoder()
  for (const value of [
    form.vendor,
    form.renderer,
    ...(form.mode === 'preserve' ? [] : [form.version]),
  ]) {
    if (value.includes('\0') || encoder.encode(value).length > 4096) return 'text_invalid'
  }
  if (form.mode === 'preserve') return
  if (
    form.version &&
    !/^OpenGL ES(?:-CM|-CL)? (?:1\.[01]|2\.0|3\.[012])(?:\.\d+)?(?: .*)?$/u.test(form.version)
  ) {
    return 'version_invalid'
  }
  if (form.extensionsEnabled) {
    const list = extensions(form)
    if (
      list.length > 512 ||
      new Set(list).size !== list.length ||
      list.some((name) => name.length > 256 || !/^GL_[A-Za-z0-9_]+$/u.test(name))
    )
      return 'extensions_invalid'
  }
}

export function gpuFromForm(form: GpuFormData, existing: Runtime = {}): Runtime {
  const error = gpuFormError(form)
  if (error) throw new Error(`Invalid GPU configuration: ${error}`)
  const runtime = { ...existing }
  for (const key of keys) delete runtime[key]
  if (form.vendor !== '') runtime.gpu_vendor = form.vendor
  if (form.renderer !== '') runtime.gpu_renderer = form.renderer
  if (form.mode !== 'preserve') {
    runtime.gpu_capability_mode = form.mode
    if (form.version !== '') runtime.gpu_version = form.version
    if (form.extensionsEnabled) runtime.gpu_extensions = extensions(form)
  }
  // Explicit empty object means the form cleared the old runtime fields.
  return runtime
}
