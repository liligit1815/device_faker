<template>
  <el-dialog
    v-model="visible"
    :title="dialogTitle"
    width="760px"
    top="4vh"
    :close-on-press-escape="!saving"
    :show-close="!saving"
    :close-on-click-modal="false"
    :append-to-body="true"
    :destroy-on-close="true"
    :z-index="2001"
    class="app-config-dialog profile-dialog"
    modal-class="profile-dialog-modal"
  >
    <el-form :model="formData" label-position="top" class="template-editor-form" @submit.prevent>
      <div class="editor-top">
        <p class="scope-hint">{{ app?.packageName }} · {{ statusText }}</p>
        <p v-if="hasCustomConfig && hasTemplateConfig" class="scope-hint">
          {{ t('editor.custom_priority') }}
        </p>
        <div class="mode-tabs">
          <el-button
            :type="activeTab === 'custom' ? 'primary' : 'default'"
            @click="activeTab = 'custom'"
            >{{ t('apps.dialog.mode_custom') }}</el-button
          >
          <el-button
            :type="activeTab === 'template' ? 'primary' : 'default'"
            @click="activeTab = 'template'"
            >{{ t('apps.dialog.mode_template') }}</el-button
          >
        </div>
        <ProfileSections
          v-show="activeTab === 'custom'"
          :model-value="section"
          @update:model-value="selectSection"
        />
      </div>
      <div ref="scrollArea" class="editor-content">
        <div v-show="activeTab === 'custom'">
          <el-switch
            v-model="hasCustomConfig"
            :active-text="t('apps.dialog.mode_custom')"
            class="enable-custom"
          />
          <TemplateFormFields v-model:identity-scope="identityScope" :section="section" />
        </div>
        <div v-show="activeTab === 'template'">
          <el-switch
            v-model="hasTemplateConfig"
            :active-text="t('apps.dialog.mode_template')"
            class="enable-custom"
          />
          <el-form-item :label="t('apps.dialog.mode_template')">
            <el-select
              v-model="selectedTemplate"
              filterable
              clearable
              :placeholder="t('apps.dialog.select_template_placeholder')"
              style="width: 100%"
            >
              <el-option
                v-for="option in templateOptions"
                :key="option.name"
                :label="option.label"
                :value="option.name"
              />
            </el-select>
          </el-form-item>
        </div>
      </div>
    </el-form>
    <template #footer>
      <p v-if="saveError" class="editor-save-error" role="alert">{{ saveError }}</p>
      <div class="editor-actions">
        <el-button :disabled="saving" @click="visible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="saving" @click="saveAppConfig">{{
          t('common.save')
        }}</el-button>
      </div>
    </template>
  </el-dialog>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { toast } from 'kernelsu-alt'
import { useConfigStore } from '../../stores/config'
import { useI18n } from '../../utils/i18n'
import type { InstalledApp } from '../../types'
import { provideDeviceFakerForm } from '../../composables/useDeviceFakerForm'
import TemplateFormFields from '../templates/TemplateFormFields.vue'
import ProfileSections from '../shared/ProfileSections.vue'
import { profileFormError, type ProfileSection } from '../../utils/profileEditor'
import { applyAppSelection } from '../../utils/appSelection'
import '../shared/profileEditor.css'

const props = defineProps<{ modelValue: boolean; app: InstalledApp | null }>()
const emit = defineEmits<{ 'update:modelValue': [boolean]; saved: [] }>()
const configStore = useConfigStore()
const { t } = useI18n()
const visible = computed({
  get: () => props.modelValue,
  set: (value) => emit('update:modelValue', value),
})
const dialogTitle = computed(() =>
  t('apps.dialog.config_title', { name: props.app?.appName || '' })
)
const activeTab = ref<'custom' | 'template'>('custom')
const hasCustomConfig = ref(false),
  hasTemplateConfig = ref(false)
const selectedTemplate = ref(''),
  saving = ref(false),
  saveError = ref('')
const section = ref<ProfileSection>('basic'),
  identityScope = ref('common')
const scrollArea = ref<HTMLElement>()
const { formData, resetForm, fillFromAppConfig, toAppConfig } = provideDeviceFakerForm()
const statusText = computed(() =>
  props.app && configStore.isPackageConfigured(props.app.packageName)
    ? t('editor.bound_saved')
    : configStore.resolvePackageMatchesFor(props.app?.packageName || '')
      ? t('editor.clone_unbound')
      : t('editor.not_configured')
)
const templateOptions = computed(() =>
  Object.entries(configStore.templates).map(([name, value]) => ({
    name,
    label: `${name} · ${value.brand || ''} ${value.model || ''}`.trim(),
  }))
)
function selectSection(value: ProfileSection) {
  section.value = value
  void nextTick(() => {
    if (scrollArea.value) scrollArea.value.scrollTop = 0
  })
}
async function saveAppConfig() {
  if (!props.app || saving.value) return
  saveError.value = ''
  if (hasCustomConfig.value) {
    const error = profileFormError(formData.value, t)
    if (error) {
      activeTab.value = 'custom'
      identityScope.value = error.scope ?? 'common'
      selectSection(error.section)
      saveError.value = error.message
      return
    }
  }
  if (hasTemplateConfig.value && !selectedTemplate.value) {
    activeTab.value = 'template'
    saveError.value = t('apps.messages.select_template')
    return
  }
  saving.value = true
  try {
    const packageName = props.app.packageName
    // Conversions, including all SIM slots, must stay inside the error boundary.
    const custom = hasCustomConfig.value ? toAppConfig(packageName) : null
    const templateName = hasTemplateConfig.value ? selectedTemplate.value : null
    await configStore.editConfig((candidate) =>
      applyAppSelection(candidate, packageName, templateName, custom)
    )
    toast(t('apps.messages.saved'))
    visible.value = false
    emit('saved')
  } catch (error) {
    saveError.value = error instanceof Error ? error.message : String(error)
  } finally {
    saving.value = false
  }
}
watch(selectedTemplate, (value) => {
  hasTemplateConfig.value = !!value
})
watch(
  () => [props.app, props.modelValue],
  () => {
    if (!props.modelValue || !props.app) return
    resetForm()
    section.value = 'basic'
    identityScope.value = 'common'
    saveError.value = ''
    const matches = configStore.resolvePackageMatchesFor(props.app.packageName)
    hasCustomConfig.value = !!matches?.appMatch
    selectedTemplate.value = matches?.templateMatch?.templateName ?? ''
    hasTemplateConfig.value = !!matches?.templateMatch
    if (matches?.appMatch) fillFromAppConfig(matches.appMatch.app)
    activeTab.value = matches?.appMatch ? 'custom' : matches?.templateMatch ? 'template' : 'custom'
  },
  { immediate: true }
)
</script>

<style scoped>
.mode-tabs {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin: 8px 0 12px;
}
.scope-hint {
  margin: 6px 0;
  font-size: 12px;
  color: var(--text-secondary);
  overflow-wrap: anywhere;
}
.enable-custom {
  margin-bottom: 12px;
}
</style>
