import type { AppConfig, Config } from '../types'
import { configWriteKey, filterOutOwnConfigKeys, ownConfigKeys } from './package.ts'

/** Saving a clone always materializes its own key; a bare package is only a candidate. */
export function applyAppSelection(
  candidate: Config,
  packageName: string,
  templateName: string | null,
  custom: AppConfig | null
) {
  const key = configWriteKey(packageName, null)
  if (templateName && !candidate.templates?.[templateName])
    throw new Error('所选模板已不存在，请重新选择')
  for (const [name, template] of Object.entries(candidate.templates ?? {})) {
    const packages = filterOutOwnConfigKeys(template.packages ?? [], packageName)
    if (name === templateName) packages.push(key)
    template.packages = [...new Set(packages)]
  }
  const own = new Set(ownConfigKeys(packageName))
  candidate.apps = (candidate.apps ?? []).filter((app) => !own.has(app.package))
  if (custom) candidate.apps.push({ ...custom, package: key })
}
