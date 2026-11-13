<template>
  <nav class="editor-nav" :aria-label="t('editor.sections')">
    <button
      v-for="item in sections"
      :key="item"
      type="button"
      :aria-pressed="modelValue === item"
      :class="{ active: modelValue === item }"
      @click="$emit('update:modelValue', item)"
    >
      {{ t(`editor.${item}`) }}
    </button>
  </nav>
</template>
<script setup lang="ts">
import { computed } from 'vue'
import { profileSections, type ProfileSection } from '../../utils/profileEditor'
import { useI18n } from '../../utils/i18n'
const props = defineProps<{ modelValue: ProfileSection; apps?: boolean }>()
defineEmits<{ 'update:modelValue': [ProfileSection] }>()
const { t } = useI18n()
const sections = computed(() =>
  profileSections.filter((section) => props.apps || section !== 'apps')
)
</script>
