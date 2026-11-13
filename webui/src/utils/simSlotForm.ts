import type { DeviceInfo, SimSlotProfiles } from '../types'
import {
  identityKeys,
  identityFieldError,
  identityToForm,
  type IdentityFormData,
} from './identityForm.ts'

type Runtime = NonNullable<DeviceInfo['runtime']>
export type SimSlotFormData = IdentityFormData & { network_type: string }
export type SimSlotsFormData = Record<string, SimSlotFormData>
const simKeys = [
  ...identityKeys.filter((key) => key !== 'android_id' && key !== 'gsf_id'),
  'network_type',
] as const

export function simSlotFieldError(
  key: (typeof simKeys)[number],
  value: string
): string | undefined {
  if (key === 'network_type')
    return value === '' || /^(?:[0-9]|1[0-9]|20)$/u.test(value) ? undefined : 'enum_invalid'
  return identityFieldError(key, value)
}

export function normalizeSimSlots(value: unknown): SimSlotProfiles {
  const isRecord = (v: unknown): v is Record<string, unknown> =>
    typeof v === 'object' && v !== null && !Array.isArray(v)
  if (!isRecord(value)) throw new Error('sim_slots must be a table')
  const slots: SimSlotProfiles = {}
  for (const [slot, fields] of Object.entries(value)) {
    if (!/^[0-7]$/u.test(slot) || !isRecord(fields)) throw new Error('Invalid logical SIM slot')
    const normalized: Record<string, string | number> = {}
    for (const [key, field] of Object.entries(fields)) {
      if (!simKeys.some((candidate) => candidate === key)) throw new Error('Unsupported SIM field')
      const typed = key as (typeof simKeys)[number]
      const numeric = ['sim_state', 'phone_type', 'network_type'].includes(key)
      if (
        (numeric
          ? typeof field !== 'number' || !Number.isInteger(field)
          : typeof field !== 'string') ||
        field === '' ||
        simSlotFieldError(typed, String(field))
      )
        throw new Error(`Invalid SIM field: ${key}`)
      normalized[key] = field as string | number
    }
    if (Object.keys(normalized).length) slots[slot] = normalized
  }
  return slots
}

export function simSlotsToForm(runtime: Runtime = {}): SimSlotsFormData {
  const slots = normalizeSimSlots(runtime.sim_slots ?? {})
  return Object.fromEntries(
    Array.from({ length: 8 }, (_, index) => {
      const slot = String(index),
        values = slots[slot] ?? {}
      return [slot, { ...identityToForm(values), network_type: String(values.network_type ?? '') }]
    })
  )
}

export function simSlotsFromForm(form: SimSlotsFormData, existing: Runtime = {}): Runtime {
  const entries: SimSlotProfiles = {}
  for (const [slot, values] of Object.entries(form)) {
    const fields: Record<string, string | number> = {}
    for (const key of simKeys)
      if (values[key] !== '') {
        if (simSlotFieldError(key, values[key])) throw new Error(`Invalid SIM field: ${key}`)
        fields[key] = ['sim_state', 'phone_type', 'network_type'].includes(key)
          ? Number(values[key])
          : values[key]
      }
    entries[slot] = fields
  }
  const slots = normalizeSimSlots(entries)
  const runtime = { ...existing }
  delete runtime.sim_slots
  if (Object.keys(slots).length) runtime.sim_slots = slots
  return runtime
}
