import { describe, expect, it } from 'vitest';
import { detectLanguage } from './detect';

describe('detectLanguage', () => {
  it.each([
    [['ru-RU'], 'ru'],
    [['ru'], 'ru'],
    [['en-US'], 'en'],
    [['zh'], 'zh-CN'],
    [['zh-CN'], 'zh-CN'],
    [['zh-Hans-CN'], 'zh-CN'],
    [['zh-SG'], 'zh-CN'],
    [['zh-TW'], 'en'],
    [['zh-HK'], 'en'],
    [['zh-Hant'], 'en'],
    [['de-DE'], 'en'],
    [[], 'en'],
    [['de-DE', 'ru-RU'], 'ru'],
  ])('%j → %s', (langs, expected) => {
    expect(detectLanguage(langs)).toBe(expected);
  });
});
