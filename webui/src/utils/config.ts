import type { AppConfig, Config, DeviceInfo, Template, TemplateMeta } from '../types'
import {
  assertKeys,
  DEVICE_KEYS,
  DEVICE_STRING_KEYS,
  TEMPLATE_KEYS,
  numericSetting,
  strictRuntime,
} from './configValidation.ts'

type UnknownRecord = Record<string, unknown>

function isRecord(value: unknown): value is UnknownRecord {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function asOptionalString(value: unknown): string | undefined {
  if (typeof value !== 'string') {
    return undefined
  }

  return value.trim().length > 0 ? value : undefined
}

function asOptionalInteger(value: unknown): number | undefined {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < 0) {
    return undefined
  }

  return value
}

function normalizePackages(value: unknown): string[] | undefined {
  if (value === undefined) return
  if (!Array.isArray(value) || value.some((item) => typeof item !== 'string' || !item.trim()))
    throw new Error('packages: 必须是非空应用标识的数组')
  return [...new Set(value as string[])]
}
function normalizeDeviceInfoFields(source: UnknownRecord): Partial<DeviceInfo> {
  const normalized: Partial<DeviceInfo> = {}
  for (const key of DEVICE_STRING_KEYS) {
    const value = source[key]
    if (value === undefined) continue
    if (
      typeof value !== 'string' ||
      value.includes('\0') ||
      new TextEncoder().encode(value).length > 4096
    )
      throw new Error(`${key}: 必须是有效字符串（最多 4096 字节）`)
    if (value !== '') normalized[key] = value
  }
  if (source.runtime !== undefined) normalized.runtime = strictRuntime(source.runtime)
  normalized.sdk_int = numericSetting(source.sdk_int, 'sdk_int')
  normalized.dpi = numericSetting(source.dpi, 'dpi') as number | undefined
  if (source.custom_props !== undefined) {
    if (!isRecord(source.custom_props)) throw new Error('custom_props: 必须是属性表')
    normalized.custom_props = {}
    for (const [key, value] of Object.entries(source.custom_props)) {
      if (
        !/^[A-Za-z0-9._-]{1,256}$/.test(key) ||
        typeof value !== 'string' ||
        value.includes('\0') ||
        new TextEncoder().encode(value).length > 4096
      )
        throw new Error(`custom_props.${key}: 属性名称或值无效`)
      if (key === 'ro.build.version.sdk' && value !== '__DELETE__') {
        if (!/^\d+$/.test(value)) throw new Error('custom_props.ro.build.version.sdk: 必须是正整数')
        numericSetting(Number(value), 'sdk_int')
      }
      normalized.custom_props[key] = value
    }
  }
  for (const key of ['force_denylist_unmount', 'companion_resetprop'] as const) {
    if (source[key] !== undefined && typeof source[key] !== 'boolean')
      throw new Error(`${key}: 必须是布尔值`)
    if (source[key] !== undefined) normalized[key] = source[key] as boolean
  }
  return Object.fromEntries(Object.entries(normalized).filter(([, value]) => value !== undefined))
}

export function sanitizeTemplate(input: unknown): Template {
  if (!isRecord(input)) throw new Error('模板必须是配置表')
  const source = input
  assertKeys(source, TEMPLATE_KEYS, 'template')
  const normalized: Template = {
    ...normalizeDeviceInfoFields(source),
  }

  const packages = normalizePackages(source.packages)
  if (packages !== undefined) {
    normalized.packages = packages
  }

  const meta = extractTemplateMeta(source)
  if (meta !== undefined) {
    Object.assign(normalized, meta)
  }

  return normalized
}

export function sanitizeAppConfig(input: unknown): AppConfig | null {
  if (!isRecord(input)) throw new Error('应用必须是配置表')
  const source = input
  assertKeys(source, [...DEVICE_KEYS, 'package'], 'app')
  const packageName = asOptionalString(source.package)

  if (!packageName) {
    throw new Error('package: 应用标识不能为空')
  }

  const normalized: AppConfig = {
    package: packageName,
    ...normalizeDeviceInfoFields(source),
  }

  return normalized
}

export function sanitizeConfigForSave(input: Config): Config {
  assertKeys(
    input as UnknownRecord,
    [
      'revision',
      'bindings',
      'templates',
      'apps',
      'debug',
      'default_force_denylist_unmount',
      'default_hide_maps',
    ],
    'config'
  )
  for (const key of ['debug', 'default_force_denylist_unmount'] as const)
    if (input[key] !== undefined && typeof input[key] !== 'boolean')
      throw new Error(`${key}: 必须是布尔值`)
  if (input.templates !== undefined && !isRecord(input.templates))
    throw new Error('templates: 必须是配置表')
  if (input.apps !== undefined && !Array.isArray(input.apps)) throw new Error('apps: 必须是数组')
  validateInstallationMetadata(input)
  const normalized: Config = {}
  if (input.revision !== undefined) normalized.revision = input.revision
  if (input.bindings !== undefined)
    normalized.bindings = Object.fromEntries(
      Object.entries(input.bindings).map(([key, binding]) => [
        key,
        { uid: binding.uid, signers: [...binding.signers] },
      ])
    )

  if (input.default_force_denylist_unmount === true) {
    normalized.default_force_denylist_unmount = true
  }

  if (input.debug === true) {
    normalized.debug = true
  }

  if (input.templates) {
    const templates = Object.entries(input.templates).reduce<Record<string, Template>>(
      (result, [name, template]) => {
        const templateName = name.trim()
        if (!templateName || templateName !== name) throw new Error('模板名称不能为空或带首尾空白')

        const sanitizedTemplate = sanitizeTemplate(template)
        if (Object.keys(sanitizedTemplate).length > 0) {
          Object.defineProperty(result, templateName, {
            value: sanitizedTemplate,
            enumerable: true,
            configurable: true,
            writable: true,
          })
        }

        return result
      },
      {}
    )

    if (Object.keys(templates).length > 0) {
      normalized.templates = templates
    }
  }

  if (input.apps) {
    const apps = input.apps
      .map((appConfig) => sanitizeAppConfig(appConfig))
      .filter((appConfig): appConfig is AppConfig => appConfig !== null)

    if (apps.length > 0) {
      normalized.apps = apps
    }
  }

  installationTargets(normalized)
  return normalized
}

export type TemplateEntry = { name: string; template: Template }

/**
 * 找出被多个模板同时声明的包名。
 *
 * 运行时（src/config.rs find_template_for_package）只取书写顺序最先的那一个模板，
 * 其余被静默丢弃——这是「明明配了 A 机型却生效了 B 机型」的成因。
 * 返回按包名字母序排列的条目，便于 UI 稳定展示。
 *
 * @param entries 模板条目，**必须按 config.toml 的书写顺序传入**（UI 顺序即运行时优先级）
 */
export function findConflictingPackages(
  entries: readonly TemplateEntry[]
): Array<{ packageName: string; templates: string[] }> {
  const claimants = new Map<string, string[]>()

  entries.forEach(({ name, template }) => {
    for (const pkg of template.packages ?? []) {
      const list = claimants.get(pkg)
      if (list) {
        // 同一模板内重复写同一个包名不算冲突
        if (!list.includes(name)) list.push(name)
      } else {
        claimants.set(pkg, [name])
      }
    }
  })

  return Array.from(claimants.entries())
    .filter(([, names]) => names.length > 1)
    .map(([packageName, templates]) => ({ packageName, templates }))
    .sort((a, b) => a.packageName.localeCompare(b.packageName))
}

/**
 * 某个包名被哪些模板声明（按传入顺序）。长度 > 1 即为配置歧义。
 */
export function templatesClaimingPackage(
  entries: readonly TemplateEntry[],
  packageName: string
): string[] {
  return entries
    .filter(({ template }) => (template.packages ?? []).includes(packageName))
    .map(({ name }) => name)
}

export function mergeTemplateWithExisting(
  existing: Template | undefined,
  next: Template
): Template {
  const merged = {
    ...(existing || {}),
    ...next,
  } as Template

  if (next.custom_props === undefined && existing?.custom_props !== undefined) {
    merged.custom_props = existing.custom_props
  }

  return merged
}

export function mergeAppConfigWithExisting(
  existing: AppConfig | undefined,
  next: AppConfig
): AppConfig {
  const merged = {
    ...(existing || {}),
    ...next,
  } as AppConfig

  if (next.custom_props === undefined && existing?.custom_props !== undefined) {
    merged.custom_props = existing.custom_props
  }

  return merged
}

export function extractTemplateMeta(input: unknown): TemplateMeta | undefined {
  const source = isRecord(input) ? input : {}
  const meta: TemplateMeta = {}
  for (const key of ['version', 'author', 'description'])
    if (
      source[key] !== undefined &&
      (typeof source[key] !== 'string' ||
        new TextEncoder().encode(source[key] as string).length > 4096 ||
        (source[key] as string).includes('\0'))
    )
      throw new Error(`${key}: 必须是字符串`)
  if (
    source.version_code !== undefined &&
    (typeof source.version_code !== 'number' ||
      !Number.isSafeInteger(source.version_code) ||
      source.version_code < 0)
  )
    throw new Error('version_code: 必须是非负整数')

  const version = asOptionalString(source.version)
  if (version !== undefined) {
    meta.version = version
  }

  const versionCode = asOptionalInteger(source.version_code)
  if (versionCode !== undefined) {
    meta.version_code = versionCode
  }

  const author = asOptionalString(source.author)
  if (author !== undefined) {
    meta.author = author
  }

  const description = asOptionalString(source.description)
  if (description !== undefined) {
    meta.description = description
  }

  return Object.keys(meta).length > 0 ? meta : undefined
}
import { validateInstallationMetadata, installationTargets } from './installationIdentity.ts'
