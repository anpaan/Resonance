// Current theme. Not saved yet (T-022).
import { getCurrentWindow } from '@tauri-apps/api/window'

export type Theme = 'dark' | 'light'

let current = $state<Theme>('dark')

export const theme = {
  get current(): Theme {
    return current
  },
}

export async function setTheme(next: Theme): Promise<void> {
  current = next
  document.documentElement.dataset.theme = next
  // The native title bar follows the app theme.
  await getCurrentWindow().setTheme(next)
}
