import type { DeviceInfo } from '../types'
type Runtime = NonNullable<DeviceInfo['runtime']>
const keys = ['latitude', 'longitude', 'altitude', 'accuracy'] as const
export type LocationFormData = Record<(typeof keys)[number], string>
export function locationToForm(runtime: Runtime = {}): LocationFormData {
  return Object.fromEntries(
    keys.map((key) => [key, String(runtime[key] ?? '')])
  ) as LocationFormData
}
function number(value: string): number {
  return /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/u.test(value.trim()) ? Number(value) : NaN
}
export function locationFormError(form: LocationFormData): string | undefined {
  const latitude = form.latitude.trim(),
    longitude = form.longitude.trim()
  if (!!latitude !== !!longitude || (!latitude && (form.altitude.trim() || form.accuracy.trim())))
    return 'pair_required'
  if (
    latitude &&
    (!Number.isFinite(number(latitude)) ||
      Math.abs(number(latitude)) > 90 ||
      !Number.isFinite(number(longitude)) ||
      Math.abs(number(longitude)) > 180)
  )
    return 'coordinates_invalid'
  if (form.altitude.trim() && !Number.isFinite(number(form.altitude))) return 'altitude_invalid'
  if (form.accuracy.trim()) {
    const accuracy = Math.fround(number(form.accuracy))
    if (!Number.isFinite(accuracy) || accuracy <= 0) return 'accuracy_invalid'
  }
}
export function locationFromForm(form: LocationFormData, existing: Runtime = {}): Runtime {
  const error = locationFormError(form)
  if (error) throw new Error(`Invalid location configuration: ${error}`)
  const runtime = { ...existing }
  for (const key of keys) {
    delete runtime[key]
    if (form[key].trim()) runtime[key] = number(form[key])
  }
  return runtime
}
