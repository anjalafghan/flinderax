/**
 * A smaller copy of a kept date's photo. Only date photos have them; the signature covers the photo, so the
 * same link works with `thumb` added (once: the server refuses it twice). Anything else is left as it is.
 */
function sized(url: string, thumb: 1 | 2): string {
  return /\/history\/\d+\/photos\/\d+\?/.test(url) ? `${url.replace(/&thumb=\d$/, "")}&thumb=${thumb}` : url;
}

/** The 400px copy, for lists and grids. */
export const thumbOf = (url: string) => sized(url, 1);

/** The 900px copy, for a print on a page: sharp on a phone, a third of the full photo to fetch. */
export const printOf = (url: string) => sized(url, 2);
