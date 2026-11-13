import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import type { Config, Template, AppConfig } from '../types'
import { readFile, fileExists, mkdir } from '../utils/ksu'
import { parse as parseToml, stringify as stringifyToml } from 'smol-toml'
import { resolvePackageConfig, resolvePackageMatches } from '../utils/package'
import { toast } from 'kernelsu-alt'
import { useI18n } from '../utils/i18n'
import { legacyMappingRequests } from '../utils/legacyConfig'
import {
  InstallationError,
  installationTarget,
  installationTargets,
  unboundInstallations,
} from '../utils/installationIdentity.ts'
import { prepareInstallationBindings } from '../utils/installationQuery'
import {
  mergeAppConfigWithExisting,
  mergeTemplateWithExisting,
  sanitizeConfigForSave,
} from '../utils/config'

import { CONFIG_PATH, commitConfigFile } from '../utils/configCommit'
import { checkConfigSize, MAX_CONFIG_BYTES } from '../utils/configValidation'
const MODULE_PROP_PATH = '/data/adb/modules/device_faker_ext/module.prop'
const CONFIG_BACKUP_KEY = 'device_faker_ext_config_backup_v1'

export const useConfigStore = defineStore('config', () => {
  const config = ref<Config>({})
  const ignoredMappingSettings = computed(() => legacyMappingRequests(config.value))
  const unboundInstallationCount = computed(() => unboundInstallations(config.value))
  const moduleVersion = ref('0.0.0')
  const moduleAuthor = ref('Seyud')
  const loading = ref(false)
  const error = ref<string | null>(null)
  const bootstrapping = ref(false)
  const configReady = ref(false)
  const moduleMetaReady = ref(false)
  const templateOrder = ref<string[]>([])
  const { t } = useI18n()

  let bootstrapPromise: Promise<void> | null = null
  let saveQueue: Promise<void> = Promise.resolve()
  let diskContent: string | null = null
  const writable = ref(false)
  let draft: Config | null = null
  function editable(): Config {
    if (!draft) throw new Error('配置修改必须在事务内执行')
    return draft
  }

  function saveConfigBackup(content: string) {
    if (typeof localStorage === 'undefined') return
    try {
      localStorage.setItem(CONFIG_BACKUP_KEY, content)
    } catch {
      /* optional cache */
    }
  }

  function rebuildTemplateOrder() {
    templateOrder.value = Object.keys(config.value.templates || {})
  }

  // 加载配置文件
  async function loadConfig() {
    loading.value = true
    writable.value = false
    error.value = null
    try {
      let content: string | null = null

      try {
        content = await readFile(CONFIG_PATH, MAX_CONFIG_BYTES)
      } catch {
        content = null
      }

      if (content && content.trim().length > 0) {
        checkConfigSize(content)
        const parsed = parseToml(content) as Config
        sanitizeConfigForSave(parsed)
        config.value = parsed
        diskContent = content
        writable.value = true
        rebuildTemplateOrder()
        saveConfigBackup(content)
        return
      }

      const exists = await fileExists(CONFIG_PATH)
      if (!exists && (!content || content.trim().length === 0)) {
        // 创建默认配置
        await mkdir('/data/adb/device_faker_ext/config')
        config.value = {}
        rebuildTemplateOrder()
        diskContent = null
        writable.value = true
        await saveConfig()
        return
      }

      throw new Error(t('config.load_failed'))
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e)
      writable.value = false
      toast(error.value)
    } finally {
      loading.value = false
    }
  }

  // Capture intent synchronously; publish the draft only after the root transaction succeeds.
  function editConfig(change: (candidate: Config) => void): Promise<void> {
    const pending = saveQueue.then(async () => {
      if (!writable.value) throw new Error('配置读取失败，请修复或重新加载后再保存')
      loading.value = true
      error.value = null
      try {
        const candidate = JSON.parse(JSON.stringify(config.value)) as Config
        draft = candidate
        try {
          change(candidate)
        } finally {
          draft = null
        }
        const configToSave = await prepareInstallationBindings(sanitizeConfigForSave(candidate))
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const content = stringifyToml(configToSave as any) || '# 空配置\n'
        checkConfigSize(content)
        await commitConfigFile(diskContent, content)
        diskContent = content
        config.value = configToSave
        rebuildTemplateOrder()
        saveConfigBackup(content)
      } catch (e) {
        const message =
          e instanceof InstallationError
            ? `${t(`installation.${e.code}`)}${e.target ? ` (${e.target})` : ''}`
            : e instanceof Error
              ? e.message
              : String(e)
        error.value = message
        if (e instanceof InstallationError) e.message = message
        throw e
      } finally {
        loading.value = false
      }
    })
    saveQueue = pending.catch(() => {})
    return pending
  }
  function saveConfig(): Promise<void> {
    return editConfig(() => {})
  }

  // 加载模块版本
  async function loadModuleVersion() {
    try {
      const content = await readFile(MODULE_PROP_PATH)
      const versionMatch = content.match(/version=(.+)/)
      if (versionMatch) {
        moduleVersion.value = versionMatch[1].trim()
      }

      const authorMatch = content.match(/author=(.+)/)
      if (authorMatch) {
        moduleAuthor.value = authorMatch[1].trim()
      }
    } catch {
      // 使用默认版本
    }
  }

  async function bootstrap() {
    if (configReady.value && moduleMetaReady.value) {
      return
    }

    if (!bootstrapPromise) {
      bootstrapping.value = true
      bootstrapPromise = Promise.allSettled([
        loadConfig().finally(() => {
          configReady.value = true
        }),
        loadModuleVersion().finally(() => {
          moduleMetaReady.value = true
        }),
      ])
        .then(() => undefined)
        .finally(() => {
          bootstrapping.value = false
          bootstrapPromise = null
        })
    }

    return bootstrapPromise
  }

  // 获取所有模板（使用 computed 缓存）
  const templates = computed(() => config.value.templates || {})
  const templateEntries = computed(() => {
    const names = new Set(templateOrder.value)
    const orderedEntries = templateOrder.value.flatMap((name) => {
      const template = templates.value[name]
      return template ? [{ name, template }] : []
    })

    const remainingEntries = Object.entries(templates.value)
      .filter(([name]) => !names.has(name))
      .map(([name, template]) => ({ name, template }))

    return [...orderedEntries, ...remainingEntries]
  })

  // 获取所有应用配置（使用 computed 缓存）
  const apps = computed(() => config.value.apps || [])

  // 获取应用伪装数量（使用 computed 自动缓存）
  const deviceFakerCount = computed(() => new Set(installationTargets(config.value)).size)

  // 获取模板数量（使用 computed 自动缓存）
  const templateCount = computed(() => Object.keys(templates.value).length)

  // 兼容旧的函数式 API
  function getTemplates(): Record<string, Template> {
    return templates.value
  }

  // 兼容旧的函数式 API
  function getApps(): AppConfig[] {
    return apps.value
  }

  // 兼容旧的函数式 API
  function getDeviceFakerCount(): number {
    return deviceFakerCount.value
  }

  function setTemplate(
    name: string,
    template: Template,
    options?: { replace?: boolean; create?: boolean }
  ) {
    const candidate = editable()
    candidate.templates ??= {}
    if (options?.create && Object.hasOwn(candidate.templates, name))
      throw new Error('模板名称已存在，请更换名称')
    const value = options?.replace
      ? template
      : mergeTemplateWithExisting(
          Object.hasOwn(candidate.templates, name) ? candidate.templates[name] : undefined,
          template
        )
    Object.defineProperty(candidate.templates, name, {
      value,
      enumerable: true,
      configurable: true,
      writable: true,
    })
  }
  function renameTemplate(
    oldName: string,
    newName: string,
    template: Template,
    options?: { overwrite?: boolean }
  ) {
    const candidate = editable()
    const previous = candidate.templates ?? {}
    if (oldName !== newName && !options?.overwrite && Object.hasOwn(previous, newName))
      throw new Error('模板名称已存在，请更换名称')
    if (!Object.hasOwn(previous, oldName)) throw new Error('原模板已不存在，请重新加载')
    candidate.templates = Object.fromEntries(
      Object.entries(previous)
        .filter(([name]) => name !== newName || name === oldName)
        .map(([name, value]) => (name === oldName ? [newName, template] : [name, value]))
    )
  }
  function deleteTemplate(name: string) {
    delete editable().templates?.[name]
  }
  function setApp(app: AppConfig) {
    const candidate = editable()
    candidate.apps ??= []
    const index = candidate.apps.findIndex((value) => value.package === app.package)
    if (index >= 0) candidate.apps[index] = mergeAppConfigWithExisting(candidate.apps[index], app)
    else candidate.apps.push(app)
  }
  function deleteApp(packageName: string) {
    const candidate = editable()
    candidate.apps = candidate.apps?.filter((app) => app.package !== packageName)
  }

  // 检查包名是否已配置（与 Rust 运行时查找键一致，禁止 @userId 互相串）
  function isPackageConfigured(packageName: string): boolean {
    try {
      const key = installationTarget(packageName).key
      return (
        !!config.value.revision &&
        !!config.value.bindings?.[key] &&
        !!resolvePackageMatchesFor(packageName)
      )
    } catch {
      return false
    }
  }

  // 获取包名的最终配置（与 Rust 运行时同序：键优先，同键内 apps 先于模板）
  function getPackageConfig(
    packageName: string
  ): (Template & { source: string }) | AppConfig | null {
    const resolved = resolvePackageConfig(packageName, apps.value, templateEntries.value)
    if (!resolved) {
      return null
    }

    return resolved.kind === 'app'
      ? resolved.app
      : { ...resolved.template, source: resolved.templateName }
  }

  /**
   * 逐键扫描、命中即停的解析结果：同一键上的 [[apps]] / 模板两类命中 + 是否继承主应用回退配置。
   * 配置对话框用它判断「本实例到底用哪份配置」（与 Rust 运行时严格同源，不跨键混用）。
   */
  function resolvePackageMatchesFor(packageName: string) {
    return resolvePackageMatches(packageName, apps.value, templateEntries.value)
  }

  return {
    config,
    writable,
    ignoredMappingSettings,
    unboundInstallationCount,
    moduleVersion,
    moduleAuthor,
    loading,
    error,
    bootstrapping,
    configReady,
    moduleMetaReady,
    // Computed 属性（自动缓存）
    templates,
    templateEntries,
    apps,
    deviceFakerCount,
    templateCount,
    // 函数
    bootstrap,
    loadConfig,
    saveConfig,
    editConfig,
    loadModuleVersion,
    getTemplates,
    setTemplate,
    renameTemplate,
    deleteTemplate,
    getApps,
    setApp,
    deleteApp,
    getDeviceFakerCount,
    isPackageConfigured,
    getPackageConfig,
    resolvePackageMatchesFor,
  }
})
