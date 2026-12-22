/**
 * The 400px copy of a kept date's photo, for lists and grids. Only date photos have one; the
 * signature covers the photo, so the same link works with `thumb=1` added (once: the server refuses it twice).
 */
export function thumbOf(url: string): string {
  return /\/history\/\d+\/photos\/\d+\?/.test(url) && !url.endsWith("&thumb=1") ? `${url}&thumb=1` : url;
}
