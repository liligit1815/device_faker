<template>
  <FormSection :title="t('cpu.title')" name="cpu" :embedded="embedded">
    <el-form-item :label="t('cpu.name')">
      <el-input v-model="formData.cpu.name" :placeholder="t('cpu.real')" />
    </el-form-item>
    <el-form-item :label="t('cpu.hardware')">
      <el-input v-model="formData.cpu.hardware" :placeholder="t('cpu.real')" />
    </el-form-item>
    <el-form-item :label="t('cpu.cores')">
      <ChoiceInput v-model="formData.cpu.cores" :options="cpuCores" placeholder="1–256" />
    </el-form-item>
    <p v-if="error" class="cpu-error" role="alert">{{ t(`cpu.${error}`) }}</p>
  </FormSection>
</template>
<script setup lang="ts">
import FormSection from './FormSection.vue'
defineProps<{ embedded?: boolean }>()
import ChoiceInput from './ChoiceInput.vue'
import { cpuCores } from '../../utils/formChoices'
import { computed } from 'vue'
import { useDeviceFakerFormField } from '../../composables/useDeviceFakerForm'
import { cpuFormError } from '../../utils/cpuForm'
import { useI18n } from '../../utils/i18n'
const formData = useDeviceFakerFormField()
const { t } = useI18n()
const error = computed(() => cpuFormError(formData.value.cpu))
</script>
<style scoped>
.cpu-error {
  font-size: 0.875rem;
  line-height: 1.6;
  margin: 0 0 0.75rem;
}
.cpu-error {
  color: var(--el-color-warning);
}
</style>
