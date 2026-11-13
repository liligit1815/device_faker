<template>
  <FormSection :title="t('gpu.title')" name="gpu" :embedded="embedded">
    <el-form-item :label="t('gpu.vendor')">
      <ChoiceInput
        v-model="formData.gpu.vendor"
        :options="gpuVendors"
        :placeholder="t('gpu.real')"
      />
    </el-form-item>
    <el-form-item :label="t('gpu.renderer')">
      <el-input v-model="formData.gpu.renderer" :placeholder="t('gpu.real')" />
    </el-form-item>
    <el-form-item :label="t('gpu.mode')">
      <el-select v-model="formData.gpu.mode" style="width: 100%">
        <el-option v-for="mode in modes" :key="mode" :value="mode" :label="t(`gpu.${mode}`)" />
      </el-select>
    </el-form-item>
    <p v-if="formData.gpu.mode === 'experimental'" class="gpu-caution" role="note">
      {{ t('editor.gpu_experimental') }}
    </p>
    <p v-else-if="formData.gpu.mode === 'filter'" class="gpu-hint">{{ t('editor.gpu_filter') }}</p>
    <template v-if="formData.gpu.mode !== 'preserve'">
      <el-form-item :label="t('gpu.version')">
        <ChoiceInput
          v-model="formData.gpu.version"
          :options="gpuVersions"
          placeholder="OpenGL ES 3.0"
        />
      </el-form-item>
      <el-form-item :label="t('gpu.override_extensions')">
        <el-switch v-model="formData.gpu.extensionsEnabled" />
      </el-form-item>
      <el-form-item v-if="formData.gpu.extensionsEnabled" :label="t('gpu.extensions')">
        <el-input
          v-model="formData.gpu.extensionsText"
          type="textarea"
          :rows="5"
          placeholder="GL_OES_EGL_image"
        />
        <p class="gpu-hint">{{ t('editor.extensions') }}</p>
      </el-form-item>
    </template>
    <p v-if="error" class="gpu-caution" role="alert">{{ t(`gpu.${error}`) }}</p>
  </FormSection>
</template>

<script setup lang="ts">
import FormSection from './FormSection.vue'
defineProps<{ embedded?: boolean }>()
import ChoiceInput from './ChoiceInput.vue'
import { gpuVendors, gpuVersions } from '../../utils/formChoices'
import { computed } from 'vue'
import { useDeviceFakerFormField } from '../../composables/useDeviceFakerForm'
import { gpuFormError } from '../../utils/gpuForm'
import { useI18n } from '../../utils/i18n'
const formData = useDeviceFakerFormField()
const { t } = useI18n()
const modes = ['preserve', 'filter', 'experimental']
const error = computed(() => gpuFormError(formData.value.gpu))
</script>

<style scoped>
.gpu-hint,
.gpu-caution {
  font-size: 0.875rem;
  line-height: 1.6;
  margin: 0 0 0.75rem;
}
.gpu-hint {
  color: var(--text-secondary, #909399);
}
.gpu-caution {
  color: var(--el-color-warning);
}
</style>
