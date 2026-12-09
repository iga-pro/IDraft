import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';
import en from './locales/en.json';
import ru from './locales/ru.json';
import zh from './locales/zh-CN.json';
import type { Language } from './detect';

export function initI18n(language: Language) {
  return i18n.use(initReactI18next).init({
    resources: { en: { translation: en }, ru: { translation: ru }, 'zh-CN': { translation: zh } },
    lng: language,
    fallbackLng: 'en',
    interpolation: { escapeValue: false },
    returnNull: false,
  });
}

export function setI18nLanguage(language: Language) {
  document.documentElement.lang = language;
  return i18n.changeLanguage(language);
}

export { i18n };
