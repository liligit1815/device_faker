<template>
  <div class="device-form-fields" :class="{ sectioned: !!section }">
    <section
      v-for="group in propertyGroups"
      v-show="show(group.id)"
      :key="group.id"
      :aria-label="t(`editor.${group.id}`)"
    >
      <h3 v-if="group.id === 'hardware' || group.id === 'advanced'" class="group-heading">
        {{ t(group.id === 'hardware' ? 'editor.hardware_props' : 'editor.device_props') }}
      </h3>
      <div class="property-grid">
        <el-form-item
          v-for="key in group.fields"
          :key="key"
          :class="{ 'full-width': key === 'fingerprint' || key === 'soc_model' }"
          :label="
            t(`templates.fields.${labelKey(key)}`) +
            (key === 'dpi' ? ` · ${t('editor.global')}` : '')
          "
        >
          <ChoiceInput
            v-if="key in options"
            v-model="formData[key]"
            :options="options[key as keyof typeof options]"
            :placeholder="
              section ? t('editor.choose') : t(`templates.placeholders.${labelKey(key)}`)
            "
          />
          <el-input
            v-else
            v-model="formData[key]"
            :type="
              key === 'fingerprint'
                ? 'textarea'
                : (key === 'sdk_int' && formData[key] !== '__DELETE__') || key === 'dpi'
                  ? 'number'
                  : 'text'
            "
            clearable
            :rows="3"
            :min="key === 'dpi' ? 120 : undefined"
            :max="key === 'dpi' ? 640 : undefined"
            :placeholder="
              section ? t('editor.optional') : t(`templates.placeholders.${labelKey(key)}`)
            "
          />
        </el-form-item>
      </div>
    </section>

    <div v-show="show('hardware')">
      <GpuFormFields :embedded="!!section" />
      <CpuFormFields :embedded="!!section" />
    </div>
    <div v-show="show('identity')">
      <IdentityFormFields v-model:scope="identityScope" :embedded="!!section" />
    </div>
    <div v-show="show('network')"><NetworkFormFields :embedded="!!section" /></div>
    <div v-show="show('location')"><LocationFormFields :embedded="!!section" /></div>
    <div v-show="show('apps')"><slot name="packages" /></div>
    <div v-show="show('advanced')">
      <el-form-item :label="`${t('templates.fields.companion_resetprop')} · ${t('editor.global')}`">
        <el-select
          v-model="formData.companion_resetprop"
          :placeholder="t('common.default') + ' (' + t('common.disabled') + ')'"
          clearable
          style="width: 100%"
        >
          <el-option :label="t('common.enabled')" :value="true" />
          <el-option :label="t('common.disabled')" :value="false" />
        </el-select>
      </el-form-item>
      <FormSection
        :title="t('templates.fields.custom_props')"
        name="customProps"
        :embedded="!!section"
      >
        <div v-if="formData.customProps.length === 0" class="custom-props-empty">
          {{ t('templates.customProps.empty') }}
        </div>

        <div v-for="(entry, index) in formData.customProps" :key="index" class="custom-prop-entry">
          <div class="custom-prop-row">
            <el-input
              v-model="entry.key"
              :placeholder="t('templates.placeholders.custom_prop_key')"
            />
            <span class="custom-prop-separator">=</span>
            <el-input
              v-model="entry.value"
              :disabled="isSpecialValue(entry.value)"
              :placeholder="t('templates.placeholders.custom_prop_value')"
            />
          </div>
          <div class="custom-prop-actions">
            <el-button class="custom-prop-icon-btn" @click="removeCustomProp(index)">
              <Trash :size="16" />
            </el-button>
            <el-dropdown
              trigger="click"
              @command="(command: string) => applySpecialValue(index, command)"
            >
              <el-button
                class="custom-prop-icon-btn"
                :type="isSpecialValue(entry.value) ? 'primary' : 'default'"
              >
                <ChevronDown :size="16" />
              </el-button>
              <template #dropdown>
                <el-dropdown-menu>
                  <el-dropdown-item command="__EMPTY__">
                    {{ t('templates.customProps.set_empty') }}
                  </el-dropdown-item>
                  <el-dropdown-item command="__DELETE__">
                    {{ t('templates.customProps.set_delete') }}
                  </el-dropdown-item>
                  <el-dropdown-item
                    command="__CUSTOM__"
                    :disabled="!isSpecialValue(entry.value)"
                    divided
                  >
                    {{ t('templates.customProps.manual') }}
                  </el-dropdown-item>
                </el-dropdown-menu>
              </template>
            </el-dropdown>
          </div>
        </div>

        <el-button class="custom-prop-add" @click="addCustomProp">
          <Plus :size="16" />
          {{ t('templates.customProps.add') }}
        </el-button>
      </FormSection>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ChevronDown, Plus, Trash } from '@lucide/vue'
import { useI18n } from '../../utils/i18n'
import { useDeviceFakerFormField } from '../../composables/useDeviceFakerForm'
import FormSection from '../shared/FormSection.vue'
import ChoiceInput from '../shared/ChoiceInput.vue'
import { brands, manufacturers, androidVersions, characteristics } from '../../utils/formChoices'
import GpuFormFields from '../shared/GpuFormFields.vue'
import CpuFormFields from '../shared/CpuFormFields.vue'
import LocationFormFields from '../shared/LocationFormFields.vue'
import NetworkFormFields from '../shared/NetworkFormFields.vue'
import IdentityFormFields from '../shared/IdentityFormFields.vue'

const props = defineProps<{ section?: string }>()
const identityScope = defineModel<string>('identityScope', { default: 'common' })
const show = (section: string) => !props.section || props.section === section
const propertyGroups = [
  { id: 'basic', fields: ['brand', 'manufacturer', 'model', 'marketname'] },
  {
    id: 'system',
    fields: [
      'android_version',
      'sdk_int',
      'security_patch',
      'dpi',
      'build_id',
      'display_id',
      'incremental',
      'fingerprint',
    ],
  },
  { id: 'hardware', fields: ['hardware', 'board', 'soc_model'] },
  { id: 'advanced', fields: ['device', 'product', 'name', 'characteristics'] },
] as const
const options = {
  brand: brands,
  manufacturer: manufacturers,
  android_version: androidVersions,
  characteristics,
}
function labelKey(key: string) {
  return key === 'name' ? 'name_field' : key === 'marketname' ? 'market_name' : key
}
const formData = useDeviceFakerFormField()

const { t } = useI18n()

const SPECIAL_PROP_VALUES = ['__EMPTY__', '__DELETE__']

function isSpecialValue(value: string): boolean {
  return SPECIAL_PROP_VALUES.includes(value)
}

function addCustomProp() {
  formData.value.customProps.push({ key: '', value: '' })
}

function removeCustomProp(index: number) {
  formData.value.customProps.splice(index, 1)
}

function applySpecialValue(index: number, command: string) {
  const entry = formData.value.customProps[index]
  if (!entry) return
  // 恢复手动输入时清空旧的特殊值；其余命令直接写入字面量
  entry.value = command === '__CUSTOM__' ? '' : command
}
</script>

<style scoped>
.property-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0 0.875rem;
}
.property-grid .el-form-item {
  min-width: 0;
}
.full-width {
  grid-column: 1 / -1;
}
.group-heading {
  margin: 0 0 1rem;
  font-size: 0.875rem;
  font-weight: 600;
  color: var(--text);
}
.sectioned section + div {
  margin-top: 0.25rem;
}
@media (max-width: 359px) {
  .property-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
.custom-props-empty {
  color: var(--text-secondary, #909399);
  font-size: 0.875rem;
  padding: 0.25rem 0 0.75rem;
}

.custom-prop-entry {
  display: flex;
  flex-direction: column;
  gap: 0.375rem;
  margin-bottom: 0.75rem;
}

.custom-prop-row {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.custom-prop-row .el-input {
  flex: 1;
  min-width: 0;
}

.custom-prop-separator {
  flex-shrink: 0;
  color: var(--text-secondary, #909399);
  font-weight: 600;
  user-select: none;
}

.custom-prop-actions {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.custom-prop-actions :deep(.el-dropdown) {
  flex-shrink: 0;
}

.custom-prop-actions :deep(.el-dropdown:focus-visible) {
  outline: none;
}

.custom-prop-icon-btn {
  flex-shrink: 0;
  padding: 0.5rem;
}

.custom-prop-add {
  width: 100%;
  margin-top: 0.25rem;
}
</style>
