<template>
  <el-dialog
    v-model="visible"
    :title="isEditing ? t('templates.dialog.edit_title') : t('templates.dialog.new_title')"
    width="760px"
    top="4vh"
    :close-on-press-escape="!saving"
    :show-close="!saving"
    :close-on-click-modal="false"
    :append-to-body="true"
    :destroy-on-close="true"
    :z-index="2001"
    class="template-dialog profile-dialog"
    modal-class="profile-dialog-modal"
  >
    <el-form :model="formData" label-position="top" class="template-editor-form" @submit.prevent>
      <div class="editor-top">
        <el-form-item :label="t('templates.fields.name')" required>
          <el-input v-model="templateNameInput" :placeholder="t('editor.name')" />
        </el-form-item>

        <ProfileSections :model-value="section" apps @update:model-value="selectSection" />
      </div>
      <div ref="scrollArea" class="editor-content">
        <TemplateFormFields v-model:identity-scope="identityScope" :section="section">
          <template #packages>
            <el-form-item :label="t('templates.fields.packages')">
              <div class="package-manager">
                <div :class="['package-input-wrapper', { 'stacked-layout': locale === 'en' }]">
                  <el-autocomplete
                    v-model="packageInput"
                    :fetch-suggestions="searchPackages"
                    :placeholder="t('templates.placeholders.packages')"
                    clearable
                    class="package-autocomplete"
                    @keyup.enter="addPackage"
                  >
                    <template #default="{ item }">
                      <div class="package-suggestion">
                        <div class="app-info">
                          <div class="app-name">{{ item.appName }}</div>
                          <div class="package-name">{{ item.packageName }}</div>
                        </div>
                      </div>
                    </template>
                  </el-autocomplete>
                  <el-button type="primary" :disabled="!packageInput" @click="addPackage">
                    {{ t('templates.actions.add') }}
                  </el-button>
                </div>

                <div v-if="formData.packages.length > 0" class="package-list">
                  <div v-for="(pkg, index) in formData.packages" :key="pkg" class="package-item">
                    <div class="package-info">
                      <span class="package-name-text">{{ pkg }}</span>
                      <span v-if="getAppName(pkg)" class="app-name-text">{{
                        getAppName(pkg)
                      }}</span>
                    </div>
                    <el-button type="danger" size="small" circle @click="removePackage(index)">
                      ×
                    </el-button>
                  </div>
                </div>
                <div v-else class="package-list-empty">{{ t('editor.no_apps') }}</div>
              </div>
            </el-form-item>
          </template>
        </TemplateFormFields>
      </div>
    </el-form>

    <template #footer>
      <p v-if="saveError" class="editor-save-error" role="alert">{{ saveError }}</p>
      <div class="editor-actions">
        <el-button :disabled="saving" @click="visible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="saving" @click="saveTemplate">{{
          t('common.save')
        }}</el-button>
      </div>
    </template>
  </el-dialog>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useConfigStore } from '../../stores/config'
import { useAppsStore } from '../../stores/apps'
import { useI18n } from '../../utils/i18n'
import { useLazyMessageBox } from '../../utils/elementPlus'
import { toast } from 'kernelsu-alt'
import type { Template } from '../../types'
import { provideDeviceFakerForm } from '../../composables/useDeviceFakerForm'
import ProfileSections from '../shared/ProfileSections.vue'
import { profileFormError, type ProfileSection } from '../../utils/profileEditor'
import '../shared/profileEditor.css'
import TemplateFormFields from './TemplateFormFields.vue'

const props = defineProps<{
  modelValue: boolean
  isEditing: boolean
  locale: string
  templateName?: string | null
  templateData?: Template | null
}>()

const emit = defineEmits<{ 'update:modelValue': [boolean]; saved: [string] }>()

const { t } = useI18n()
const configStore = useConfigStore()
const appsStore = useAppsStore()
const getMessageBox = useLazyMessageBox()

const installedApps = computed(() => appsStore.installedApps)
const visible = computed({
  get: () => props.modelValue,
  set: (val: boolean) => emit('update:modelValue', val),
})

type Section = ProfileSection
const section = ref<Section>('basic')
const identityScope = ref('common')
const saving = ref(false)
const saveError = ref('')
const scrollArea = ref<HTMLElement>()
function selectSection(value: Section) {
  section.value = value
  void nextTick(() => {
    if (scrollArea.value) scrollArea.value.scrollTop = 0
  })
}
function showError(value: Section, message: string, scope = 'common') {
  saveError.value = message
  if (value === 'identity') identityScope.value = scope
  selectSection(value)
}

const packageInput = ref('')
const templateNameInput = ref('')

const { formData, resetForm, fillFromTemplate, toTemplate } = provideDeviceFakerForm()

watch(
  [formData, templateNameInput],
  () => {
    saveError.value = ''
  },
  { deep: true }
)

function searchPackages(
  queryString: string,
  cb: (suggestions: Array<{ value: string; appName: string; packageName: string }>) => void
) {
  const suggestions = installedApps.value
    .filter((app) => {
      const query = queryString.toLowerCase()
      return (
        app.packageName.toLowerCase().includes(query) || app.appName.toLowerCase().includes(query)
      )
    })
    .map((app) => ({
      value: app.packageName,
      appName: app.appName,
      packageName: app.packageName,
    }))
  cb(suggestions)
}

async function addPackage() {
  const pkgName = packageInput.value.trim()
  if (!pkgName) return

  if (formData.value.packages.includes(pkgName)) {
    toast(t('templates.messages.pkg_exists'))
    return
  }

  formData.value.packages.push(pkgName)
  packageInput.value = ''
}

function removePackage(index: number) {
  formData.value.packages.splice(index, 1)
}

function getAppName(packageName: string): string {
  const app = installedApps.value.find((a) => a.packageName === packageName)
  return app ? app.appName : ''
}

async function confirmRenameOverwrite(oldName: string, newName: string) {
  const messageBox = await getMessageBox()
  await messageBox.confirm(
    t('templates.dialog.rename_overwrite_confirm', { oldName, newName }),
    t('templates.dialog.rename_overwrite_title'),
    {
      confirmButtonText: t('common.confirm'),
      cancelButtonText: t('common.cancel'),
      type: 'warning',
      appendTo: 'body',
    }
  )
}

async function saveTemplate() {
  if (saving.value) return
  saveError.value = ''
  const name = templateNameInput.value.trim()
  if (!name) {
    showError('basic', t('templates.messages.name_required'))
    return
  }
  const error = profileFormError(formData.value, t)
  if (error) {
    showError(error.section, error.message, error.scope)
    return
  }
  templateNameInput.value = name

  const originalTemplateName = props.templateName?.trim() || ''
  const isRenaming =
    props.isEditing && originalTemplateName.length > 0 && originalTemplateName !== name
  let overwriteRenameTarget = false

  saving.value = true
  try {
    const template = toTemplate(props.templateData || undefined)
    if (isRenaming && Object.prototype.hasOwnProperty.call(configStore.getTemplates(), name)) {
      await confirmRenameOverwrite(originalTemplateName, name)
      overwriteRenameTarget = true
    }

    await configStore.editConfig(() => {
      if (isRenaming)
        configStore.renameTemplate(originalTemplateName, name, template, {
          overwrite: overwriteRenameTarget,
        })
      else configStore.setTemplate(name, template, { replace: true, create: !props.isEditing })
    })
    toast(t('templates.messages.saved'))
    emit('saved', name)
    visible.value = false
  } catch (e) {
    if (e === 'cancel') {
      return
    }

    console.error('Save template failed:', e)
    const errorMessage = e instanceof Error ? e.message : String(e)
    saveError.value = `${t('common.failed')}: ${errorMessage}`
  } finally {
    saving.value = false
  }
}

watch(
  () => [props.modelValue, props.isEditing, props.templateName, props.templateData],
  ([dialogVisible, editing]) => {
    if (!dialogVisible) return

    packageInput.value = ''
    section.value = 'basic'
    identityScope.value = 'common'
    saveError.value = ''
    if (editing) {
      fillFromTemplate(props.templateData!)
      templateNameInput.value = props.templateName || ''
    } else {
      resetForm()
      templateNameInput.value = ''
    }
  },
  { immediate: true }
)
</script>

<style scoped>
.package-manager {
  display: flex;
  flex-direction: column;
  gap: 1rem;
}

.package-input-wrapper {
  display: flex;
  gap: 0.5rem;
  align-items: center;
}

.package-input-wrapper.stacked-layout {
  flex-direction: column;
}

.package-autocomplete {
  width: 100%;
}

.package-input-wrapper :deep(.el-input__wrapper) {
  height: 32px;
}

.package-input-wrapper .el-button {
  height: 32px;
  padding: 0 16px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.package-input-wrapper.stacked-layout .el-button {
  width: 100%;
}

.package-suggestion {
  padding: 0.25rem 0;
}

.app-info {
  display: flex;
  flex-direction: column;
  gap: 0.125rem;
}

.app-name {
  font-size: 0.875rem;
  color: var(--text);
}

.package-name {
  font-size: 0.75rem;
  color: var(--text-secondary);
  font-family: monospace;
}

.package-list {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  padding: 0.75rem;
  background: var(--background);
  border-radius: 0.5rem;
  max-height: 300px;
  overflow-y: auto;
  scrollbar-width: none;
  -ms-overflow-style: none;
}

.package-list::-webkit-scrollbar {
  display: none;
}

.package-list-empty {
  padding: 0.5rem 0;
  text-align: left;
  color: var(--text-secondary);
  font-size: 0.875rem;
  background: var(--background);
  border-radius: 0.5rem;
}

.package-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0.625rem 0.75rem;
  background: var(--card);
  border-radius: 0.375rem;
  transition: all 0.2s ease;
}

.package-item:hover {
  background: var(--hover);
}

.package-info {
  display: flex;
  flex-direction: column;
  gap: 0.125rem;
  flex: 1;
  min-width: 0;
}

.package-name-text {
  font-size: 0.875rem;
  font-family: monospace;
  color: var(--text);
  word-break: break-all;
}

.app-name-text {
  font-size: 0.75rem;
  color: var(--text-secondary);
}
</style>
