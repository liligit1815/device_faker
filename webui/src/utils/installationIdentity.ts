import type { Config, InstallationBinding, InstallationRecord } from '../types'

export class InstallationError extends Error {
  code: 'invalid' | 'unavailable' | 'changed'
  target: string
  constructor(code: 'invalid' | 'unavailable' | 'changed', target = '') {
    super(`installation_${code}: ${target}`)
    this.code = code
    this.target = target
  }
}

export function installationTarget(value: string): { key: string; package: string; user: number } {
  const match =
    /^([A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)+)(?:@(0|[1-9][0-9]{0,4}))?$/.exec(value)
  const user = Number(match?.[2] ?? 0)
  if (!match || match[0] !== value || match[1].length > 255 || user > 21473)
    throw new InstallationError('invalid', value)
  return { key: `${match[1]}@${user}`, package: match[1], user }
}

export function installationTargets(config: Config): string[] {
  const values = [
    ...(config.apps ?? []).map((app) => app.package),
    ...Object.values(config.templates ?? {}).flatMap((template) => template.packages ?? []),
  ]
  const targets = [...new Set(values.map((value) => installationTarget(value).key))].sort()
  if (targets.length > 1024) throw new InstallationError('invalid')
  return targets
}

export function validRevision(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    value.length === 36 &&
    /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value)
  )
}

function digests(value: unknown, empty = false): value is string[] {
  return (
    Array.isArray(value) &&
    (empty || value.length > 0) &&
    value.length <= 32 &&
    value.every(
      (digest, index) =>
        typeof digest === 'string' &&
        digest.length === 64 &&
        /^[0-9a-f]{64}$/.test(digest) &&
        (index === 0 || value[index - 1] < digest)
    )
  )
}

export function validBinding(value: unknown, user: number): value is InstallationBinding {
  if (!value || typeof value !== 'object') return false
  const binding = value as InstallationBinding
  return (
    Object.keys(value).sort().join(',') === 'signers,uid' &&
    Number.isInteger(binding.uid) &&
    binding.uid <= 2147483647 &&
    Math.floor(binding.uid / 100000) === user &&
    binding.uid % 100000 >= 10000 &&
    binding.uid % 100000 < 99000 &&
    digests(binding.signers)
  )
}

export function validateInstallationMetadata(config: Config): void {
  if (config.revision !== undefined && !validRevision(config.revision))
    throw new InstallationError('invalid')
  if (config.bindings === undefined) return
  if (
    !config.bindings ||
    typeof config.bindings !== 'object' ||
    Array.isArray(config.bindings) ||
    Object.keys(config.bindings).length > 1024
  )
    throw new InstallationError('invalid')
  for (const [key, binding] of Object.entries(config.bindings)) {
    const target = installationTarget(key)
    if (target.key !== key || !validBinding(binding, target.user))
      throw new InstallationError('invalid', key)
  }
}

function validRecord(value: unknown, key: string): value is InstallationRecord {
  if (!value || typeof value !== 'object') return false
  const record = value as InstallationRecord
  const target = installationTarget(key)
  return (
    Object.keys(value).sort().join(',') === 'history,package,signers,uid,user' &&
    record.package === target.package &&
    record.user === target.user &&
    validBinding({ uid: record.uid, signers: record.signers }, target.user) &&
    digests(record.history, true) &&
    (record.signers.length > 1
      ? record.history.length === 0
      : record.history.includes(record.signers[0]))
  )
}

export function installationMatches(
  binding: InstallationBinding,
  record: InstallationRecord
): boolean {
  return (
    binding.uid === record.uid &&
    (record.signers.length > 1
      ? binding.signers.length === record.signers.length &&
        binding.signers.every((value, i) => value === record.signers[i])
      : binding.signers.length === 1 && record.history.includes(binding.signers[0]))
  )
}

// Existing pins survive saves and signed key rotation; never silently trust a replacement APK.
export function bindInstallations(
  config: Config,
  records: Record<string, unknown>,
  revision: string
): Config {
  validateInstallationMetadata(config)
  if (!validRevision(revision)) throw new InstallationError('invalid')
  const bindings: Record<string, InstallationBinding> = {}
  for (const key of installationTargets(config)) {
    const record = records[key]
    if (!validRecord(record, key)) throw new InstallationError('unavailable', key)
    const previous = config.bindings?.[key]
    if (previous && !installationMatches(previous, record))
      throw new InstallationError('changed', key)
    const binding = previous ?? record
    bindings[key] = { uid: binding.uid, signers: [...binding.signers] }
  }
  return { ...config, revision, bindings }
}

export function unboundInstallations(config: Config): number {
  try {
    validateInstallationMetadata(config)
    return installationTargets(config).filter((key) => !config.revision || !config.bindings?.[key])
      .length
  } catch {
    return 1
  }
}

export function parseInstallationQuery(
  text: string,
  keys: string[]
): { revision: string; records: Record<string, unknown> } {
  let response
  try {
    response = JSON.parse(text)
  } catch {
    throw new InstallationError('unavailable')
  }
  if (
    response?.version !== 1 ||
    !validRevision(response.revision) ||
    !response.records ||
    !response.errors ||
    typeof response.records !== 'object' ||
    typeof response.errors !== 'object'
  )
    throw new InstallationError('unavailable')
  for (const key of keys) {
    if (
      Object.prototype.hasOwnProperty.call(response.errors, key) ||
      !validRecord(response.records[key], key)
    )
      throw new InstallationError('unavailable', key)
  }
  return { revision: response.revision, records: response.records }
}
