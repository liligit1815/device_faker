import type { DeviceFakerFormData } from '../composables/useDeviceFakerForm'
import { formNumber } from './configValidation.ts'
import { identityFormError } from './identityForm.ts'
import { simSlotFieldError } from './simSlotForm.ts'
import { networkFormError } from './networkForm.ts'
import { locationFormError } from './locationForm.ts'
import { cpuFormError } from './cpuForm.ts'
import { gpuFormError } from './gpuForm.ts'

export const profileSections = [
  'basic',
  'system',
  'hardware',
  'identity',
  'network',
  'location',
  'apps',
  'advanced',
] as const
export type ProfileSection = (typeof profileSections)[number]
export function profileFormError(
  form: DeviceFakerFormData,
  t: (key: string) => string
): { section: ProfileSection; message: string; scope?: string } | undefined {
  try {
    formNumber(form.sdk_int, 'sdk_int')
    formNumber(form.dpi, 'dpi')
  } catch (e) {
    return { section: 'system', message: (e as Error).message }
  }
  for (const [scope, values] of [
    ['common', form.identity],
    ...Object.entries(form.simSlots),
  ] as const) {
    const error = identityFormError(values)
    if (error)
      return {
        section: 'identity',
        scope,
        message: `${scope === 'common' ? '' : `SIM ${scope} · `}${t(`identity.${error.key}`)}: ${t(`identity.${error.reason}`)}`,
      }
    if (scope !== 'common' && simSlotFieldError('network_type', form.simSlots[scope].network_type))
      return { section: 'identity', scope, message: `SIM ${scope} · ${t('identity.enum_invalid')}` }
  }
  const checks: [ProfileSection, string, string | undefined][] = [
    ['network', 'network', networkFormError(form.network)],
    ['location', 'location', locationFormError(form.location)],
    ['hardware', 'cpu', cpuFormError(form.cpu)],
    ['hardware', 'gpu', gpuFormError(form.gpu)],
  ]
  for (const [section, group, error] of checks)
    if (error) return { section, message: t(`${group}.${error}`) }
}
