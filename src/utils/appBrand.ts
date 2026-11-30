export function isChineseSystemLocale(): boolean {
  if (typeof navigator === 'undefined') return true;
  const langs = [...(navigator.languages ?? []), navigator.language].filter(Boolean);
  const primary = (langs[0] ?? '').toLowerCase();
  return primary.startsWith('zh');
}

export function getLocalizedAppName(): string {
  return isChineseSystemLocale() ? '柔光' : 'Mellowlight';
}
