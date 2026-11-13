import type { DeviceInfo } from '../types'
type Runtime = NonNullable<DeviceInfo['runtime']>
export interface CpuFormData {
  name: string
  hardware: string
  cores: string
}
export function cpuToForm(runtime: Runtime = {}): CpuFormData {
  return {
    name: String(runtime.cpu_name ?? ''),
    hardware: String(runtime.cpu_hardware ?? ''),
    cores: String(runtime.cpu_cores ?? ''),
  }
}
export function cpuFormError(form: CpuFormData): string | undefined {
  const encoder = new TextEncoder()
  for (const value of [form.name, form.hardware]) {
    if (
      [...value].some((c) => c.charCodeAt(0) < 32 || c.charCodeAt(0) === 127) ||
      encoder.encode(value).length > 256
    )
      return 'text_invalid'
  }
  if (
    form.cores !== '' &&
    (!/^\d+$/u.test(form.cores) || Number(form.cores) < 1 || Number(form.cores) > 256)
  )
    return 'cores_invalid'
}
export function cpuFromForm(form: CpuFormData, existing: Runtime = {}): Runtime {
  const error = cpuFormError(form)
  if (error) throw new Error(`Invalid CPU configuration: ${error}`)
  const runtime = { ...existing }
  for (const key of ['cpu_name', 'cpu_hardware', 'cpu_cores']) delete runtime[key]
  if (form.name !== '') runtime.cpu_name = form.name
  if (form.hardware !== '') runtime.cpu_hardware = form.hardware
  if (form.cores !== '') runtime.cpu_cores = Number(form.cores)
  return runtime
}
