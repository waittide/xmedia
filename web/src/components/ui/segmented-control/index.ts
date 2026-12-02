import type { Component } from 'vue'

export { default as SegmentedControl } from './SegmentedControl.vue'

export interface SegmentedOption<T extends string = string> {
  value: T
  label: string
  icon?: Component
  title?: string
  disabled?: boolean
}
