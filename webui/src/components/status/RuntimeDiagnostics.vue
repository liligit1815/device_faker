<template>
  <section class="runtime-diagnostics glass-effect">
    <div class="diagnostic-heading">
      <h2>{{ t('diagnostics.title') }}</h2>
      <el-button :loading="loading" @click="$emit('refresh')">{{
        t('diagnostics.refresh')
      }}</el-button>
    </div>
    <p class="diagnostic-hint">{{ t('diagnostics.scope') }}</p>
    <p v-if="preview">{{ t('diagnostics.preview') }}</p>
    <div ref="body" :style="{ minHeight: bodyHeight }" :aria-busy="loading">
      <p v-if="loading" class="diagnostic-hint">{{ t('diagnostics.loading') }}</p>
      <p v-if="error" role="alert" class="diagnostic-error">
        {{ t('diagnostics.failed') }}：{{ error.startsWith('diagnostics.') ? t(error) : error }}
      </p>
      <template v-if="status">
        <p class="diagnostic-hint">{{ t('diagnostics.checked_at') }}：{{ checkedTime }}</p>
        <dl class="diagnostic-meta">
          <dt>{{ t('diagnostics.revision') }}</dt>
          <dd>{{ status.revision || '—' }}</dd>
          <dt>{{ t('diagnostics.boot') }}</dt>
          <dd>{{ status.boot }}</dd>
        </dl>
        <p v-if="!status.targets.length">{{ t('diagnostics.empty') }}</p>
        <article v-for="target in status.targets" :key="target.target" class="target-status">
          <strong>{{ target.target }}</strong>
          <p>
            {{ stateText(target.state)
            }}<span v-if="target.inactive"> · {{ stateText(target.inactive) }}</span>
          </p>
          <p v-if="target.revision && target.revision !== status.revision" class="diagnostic-hint">
            {{ target.revision }}
          </p>
          <div
            v-for="process in target.processes"
            :key="`${process.pid}:${process.start_ticks}`"
            class="process-status"
          >
            <p>PID {{ process.pid }} · {{ stateText(process.state) }}</p>
            <p v-if="process.property_failures" class="diagnostic-hint">
              {{ t('diagnostics.property_failures') }} {{ process.property_failures }}
            </p>
            <p v-if="process.global_requested" class="diagnostic-hint">
              {{ t('diagnostics.global_pending') }}
            </p>
            <p v-if="process.registration" class="diagnostic-hint">
              {{ t('diagnostics.hooks') }} {{ process.registration.hooks }} ·
              {{ t('diagnostics.failures') }} {{ process.registration.failures }} ·
              {{ t('diagnostics.pending') }} {{ process.registration.pending }}<br />{{
                t('diagnostics.google')
              }}：{{ stateText(process.registration.google) }}
            </p>
          </div>
        </article>
      </template>
    </div>
  </section>
</template>
<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '../../utils/i18n'
import type { RuntimeStatus } from '../../composables/useRuntimeDiagnostics'
const { t } = useI18n()
const props = defineProps<{
  status: RuntimeStatus | null
  loading: boolean
  error: string
  checkedAt: number | null
  preview: boolean
}>()
defineEmits<{ refresh: [] }>()
const checkedTime = computed(() =>
  props.checkedAt === null ? '' : new Date(props.checkedAt).toLocaleTimeString()
)
const body = ref<HTMLElement | null>(null)
const bodyHeight = ref('')
watch(
  () => props.loading,
  (value) => {
    // Retain the card's space while old rows are removed, so polling does not
    // collapse the scroll position or leave stale process rows on screen.
    bodyHeight.value = value && body.value ? `${body.value.offsetHeight}px` : ''
  }
)
function stateText(state: string) {
  return t(`diagnostics.${state === 'failed' ? 'failed_state' : state}`)
}
</script>
<style scoped>
.runtime-diagnostics {
  padding: 20px;
  border-radius: 16px;
  overflow-wrap: anywhere;
}
.diagnostic-heading {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
}
.diagnostic-heading h2 {
  font-size: 18px;
  margin: 0;
}
.diagnostic-hint,
.diagnostic-meta {
  font-size: 12px;
  color: var(--text-secondary);
  line-height: 1.6;
}
.diagnostic-meta dd {
  margin: 0 0 8px;
  font-family: monospace;
}
.target-status {
  margin-top: 16px;
  border-top: 1px solid var(--border);
  padding-top: 12px;
  font-size: 13px;
}
.process-status {
  border-left: 2px solid var(--border);
  padding-left: 10px;
}
.diagnostic-error {
  color: var(--el-color-danger);
}
</style>
