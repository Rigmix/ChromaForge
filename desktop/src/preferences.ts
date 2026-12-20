const key = "chromaforge.desired-static-color.v1";
const initialColor = "#e7a44d";

export function isColor(value: string): boolean {
  return /^#[0-9a-f]{6}$/i.test(value);
}

export function readDesiredColor(): { color: string; storageUnavailable: boolean } {
  try {
    const saved = localStorage.getItem(key);
    return {
      color: saved !== null && isColor(saved) ? saved : initialColor,
      storageUnavailable: false,
    };
  } catch {
    return { color: initialColor, storageUnavailable: true };
  }
}

export function saveDesiredColor(color: string): boolean {
  if (!isColor(color)) return false;
  try {
    localStorage.setItem(key, color);
    return true;
  } catch {
    return false;
  }
}
