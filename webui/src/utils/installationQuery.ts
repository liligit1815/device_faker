import type { Config } from '../types'
import { execCommand } from './ksu'
import {
  bindInstallations,
  installationTarget,
  installationTargets,
  parseInstallationQuery,
} from './installationIdentity.ts'

export async function prepareInstallationBindings(config: Config): Promise<Config> {
  const targets = installationTargets(config)
  const records: Record<string, unknown> = {}
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  bytes[6] = (bytes[6] & 15) | 64
  bytes[8] = (bytes[8] & 63) | 128
  let revision = Array.from(
    bytes,
    (byte, index) =>
      `${[4, 6, 8, 10].includes(index) ? '-' : ''}${byte.toString(16).padStart(2, '0')}`
  ).join('')
  if (import.meta.env?.DEV) {
    for (const key of targets) {
      const target = installationTarget(key)
      let hash = 0
      for (const char of target.package) hash = (hash * 31 + char.charCodeAt(0)) >>> 0
      records[key] = {
        package: target.package,
        user: target.user,
        uid: target.user * 100000 + 10000 + (hash % 50000),
        signers: ['a'.repeat(64)],
        history: ['a'.repeat(64)],
      }
    }
  } else {
    for (let offset = 0; offset < targets.length; offset += 128) {
      const batch = targets.slice(offset, offset + 128)
      // Targets have already passed the strict package/user grammar. Still quote each argument.
      const command = `CLASSPATH='/data/adb/modules/device_faker_ext/identity/identity.dex' timeout 15 /system/bin/app_process /system/bin io.github.liligit1815.devicefaker.identity.IdentityService --query ${batch
        .map((key) => `'${key}'`)
        .join(' ')}`
      const result = parseInstallationQuery(await execCommand(command), batch)
      revision = result.revision
      Object.assign(records, result.records)
    }
  }
  return bindInstallations(config, records, revision)
}
