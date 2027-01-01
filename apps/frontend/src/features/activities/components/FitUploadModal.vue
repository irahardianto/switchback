<script setup lang="ts">
import { computed, ref, useTemplateRef, watch } from 'vue';
import { AlertCircle, FileUp, Upload } from 'lucide-vue-next';
import { BaseButton, BaseInput, BaseModal } from '@/components/ui';
import { validateFitFile } from '../types';
import type { UploadFitParams } from '../types';
import { formatFileSize } from './sportMeta';

interface Props {
  uploading?: boolean | undefined;
  serverError?: string | null | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  uploading: false,
  serverError: null,
});

const emit = defineEmits<{
  upload: [payload: UploadFitParams];
  clearError: [];
}>();

const open = defineModel<boolean>({ required: true });

const fileInputEl = useTemplateRef<HTMLInputElement>('fileInputEl');
const selectedFile = ref<File | null>(null);
const customName = ref('');
const clientError = ref<string | null>(null);
const isDragging = ref(false);

const activeError = computed(() => clientError.value ?? props.serverError);

watch(open, (isOpen) => {
  if (!isOpen) {
    selectedFile.value = null;
    customName.value = '';
    clientError.value = null;
    isDragging.value = false;
    emit('clearError');
  }
});

function assignFile(file: File | null | undefined): void {
  emit('clearError');
  if (!file) {
    return;
  }
  const err = validateFitFile(file);
  if (err) {
    selectedFile.value = null;
    clientError.value = err;
    return;
  }
  clientError.value = null;
  selectedFile.value = file;
}

function onFileChange(event: Event): void {
  const target = event.target as HTMLInputElement | null;
  assignFile(target?.files?.[0]);
  if (target) {
    target.value = '';
  }
}

function onDrop(event: DragEvent): void {
  isDragging.value = false;
  assignFile(event.dataTransfer?.files[0]);
}

function triggerPicker(): void {
  fileInputEl.value?.click();
}

function handleSubmit(): void {
  if (!selectedFile.value) {
    clientError.value = 'Select a .fit or .zip file before uploading.';
    return;
  }
  const err = validateFitFile(selectedFile.value);
  if (err) {
    clientError.value = err;
    return;
  }
  const trimmedName = customName.value.trim();
  emit('upload', {
    file: selectedFile.value,
    ...(trimmedName ? { name: trimmedName } : {}),
  });
}
</script>

<template>
  <BaseModal v-model="open" title="Upload FIT Activity" size="md">
    <form id="fit-upload-form" class="sb-fit-modal" @submit.prevent="handleSubmit">
      <p class="sb-fit-modal__intro">
        Import a Garmin or trainer <code>.fit</code> file (or a <code>.zip</code> containing a
        single <code>.fit</code> file, max 10 MiB) to parse high-resolution telemetry streams and
        training load.
      </p>

      <div
        :class="[
          'sb-dropzone',
          { 'sb-dropzone--dragging': isDragging, 'sb-dropzone--selected': Boolean(selectedFile) },
        ]"
        @dragenter.prevent="isDragging = true"
        @dragover.prevent="isDragging = true"
        @dragleave.prevent="isDragging = false"
        @drop.prevent="onDrop"
      >
        <input
          ref="fileInputEl"
          type="file"
          accept=".fit,.zip"
          class="sb-dropzone__input"
          aria-label="Choose FIT or ZIP file"
          :disabled="uploading"
          @change="onFileChange"
        />

        <div class="sb-dropzone__icon" aria-hidden="true">
          <FileUp :size="24" />
        </div>

        <template v-if="selectedFile">
          <p class="sb-dropzone__filename">{{ selectedFile.name }}</p>
          <p class="sb-dropzone__filesize font-telemetry">
            {{ formatFileSize(selectedFile.size) }}
          </p>
        </template>
        <template v-else>
          <p class="sb-dropzone__prompt">Drop a .fit or .zip file here</p>
          <p class="sb-dropzone__hint">Max 10 MiB compressed · Binary FIT signature verified</p>
        </template>

        <BaseButton
          type="button"
          variant="secondary"
          size="sm"
          :disabled="uploading"
          @click="triggerPicker"
        >
          {{ selectedFile ? 'Choose another file' : 'Browse files' }}
        </BaseButton>
      </div>

      <BaseInput
        v-model="customName"
        label="Activity name (optional)"
        placeholder="e.g., Boulder Canyon Tempo Ride"
        helper="Defaults to the embedded FIT session name when left blank."
        :disabled="uploading"
      />

      <div v-if="activeError" class="sb-fit-modal__error" role="alert">
        <AlertCircle :size="16" class="sb-fit-modal__error-icon" aria-hidden="true" />
        <span>{{ activeError }}</span>
      </div>
    </form>

    <template #footer>
      <BaseButton variant="ghost" :disabled="uploading" @click="open = false">Cancel</BaseButton>
      <BaseButton
        type="submit"
        form="fit-upload-form"
        variant="primary"
        :loading="uploading"
        :disabled="!selectedFile || uploading"
      >
        <template #leading>
          <Upload :size="16" aria-hidden="true" />
        </template>
        {{ uploading ? 'Parsing FIT…' : 'Upload & Parse' }}
      </BaseButton>
    </template>
  </BaseModal>
</template>

<style scoped>
.sb-fit-modal {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-fit-modal__intro {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-fit-modal__intro code {
  font-family: var(--font-mono);
  font-size: var(--text-code);
  padding: 1px 5px;
  border-radius: var(--radius-xs);
  background-color: var(--bg-subtle);
  color: var(--text-primary);
}

.sb-dropzone {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--space-2);
  padding: var(--space-6) var(--space-4);
  border: 1.5px dashed var(--border-control);
  border-radius: var(--radius-lg);
  background-color: var(--bg-subtle);
  text-align: center;
  transition: var(--transition-colors);
}

.sb-dropzone--dragging {
  border-color: var(--brand-primary);
  background-color: var(--brand-soft);
}

.sb-dropzone--selected {
  border-style: solid;
  border-color: var(--signal-ready);
  background-color: var(--signal-ready-soft);
}

.sb-dropzone__input {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip: rect(0 0 0 0);
  white-space: nowrap;
}

.sb-dropzone__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 44px;
  height: 44px;
  border-radius: var(--radius-pill);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-hairline);
  color: var(--brand-primary);
}

.sb-dropzone__prompt,
.sb-dropzone__filename {
  margin: 0;
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
  word-break: break-word;
}

.sb-dropzone__hint,
.sb-dropzone__filesize {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-fit-modal__error {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2);
  padding: var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--signal-rest-soft);
  border: 1px solid var(--signal-rest);
  color: var(--signal-rest-text);
  font-size: var(--text-body-sm);
  line-height: 1.45;
}

.sb-fit-modal__error-icon {
  flex-shrink: 0;
  margin-top: 2px;
}
</style>
