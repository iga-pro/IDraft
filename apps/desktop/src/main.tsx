import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './app/App';
import { initI18n } from './i18n';
import { settingsStore } from './stores/settings';
import './styles.css';

async function bootstrap() {
  const settings = settingsStore();
  // A broken settings file must not keep the app from starting: fall back to defaults.
  await settings
    .getState()
    .load()
    .catch((e) => console.error('settings: could not load, using defaults', e));
  await initI18n(settings.getState().language);
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}

void bootstrap();
