// The frames of a 3D keepsake, fetched as one file and usable while it is still arriving. The file is
// `KSP1`, a count, each frame's number and size, then the frames (WebP) in the order a slow line needs
// them: its moment first, then the whole turn from coarse to fine (tools/keepsakes3d/pack.py).
export class Pack {
  private parts: (Blob | undefined)[] = [];
  private pictures = new Map<number, Promise<ImageBitmap | null>>();
  private waiting: (() => void)[] = [];
  private stopper = new AbortController();
  count = 0;
  got = 0;
  failed = false;
  private url: string;

  constructor(url: string) {
    this.url = url;
    void this.load();
  }

  private async load() {
    try {
      const res = await fetch(this.url, { signal: this.stopper.signal });
      if (!res.ok || !res.body) throw new Error(String(res.status));
      const reader = res.body.getReader();
      let buf = new Uint8Array(0);
      let index: [number, number][] | null = null;
      let next = 0;
      for (;;) {
        const { done, value } = await reader.read();
        if (value) {
          const joined = new Uint8Array(buf.length + value.length);
          joined.set(buf);
          joined.set(value, buf.length);
          buf = joined;
        }
        if (!index && buf.length >= 8) {
          const v = new DataView(buf.buffer, buf.byteOffset);
          if (v.getUint32(0) !== 0x4b535031) throw new Error("not a keepsake");
          const n = v.getUint32(4, true);
          if (buf.length >= 8 + n * 8) {
            index = Array.from({ length: n }, (_, i) => [v.getUint32(8 + i * 8, true), v.getUint32(12 + i * 8, true)]);
            this.count = n;
            buf = buf.slice(8 + n * 8);
          }
        }
        if (index) {
          let at = 0;
          while (next < index.length && buf.length - at >= index[next]![1]) {
            const [frame, size] = index[next]!;
            this.parts[frame] = new Blob([buf.slice(at, at + size)], { type: "image/webp" });
            at += size;
            next += 1;
            this.got += 1;
          }
          if (at) {
            buf = buf.slice(at);
            this.tell();
          }
        }
        if (done) break;
      }
      if (!index || next < index.length) throw new Error("cut short");
    } catch {
      this.failed = true;
    }
    this.tell();
  }

  private tell() {
    this.waiting.splice(0).forEach((f) => f());
  }

  /** Once `n` frames are here, or no more are coming. */
  async ready(n: number): Promise<void> {
    while (this.got < n && !this.failed && (this.count === 0 || this.got < this.count)) await new Promise<void>((r) => this.waiting.push(r));
  }

  /** The frame nearest to `want` that has arrived, between `from` and `to`; round the end when it is a turn. */
  nearest(want: number, from: number, to: number, round = false): number | null {
    const n = to - from;
    for (let d = 0; d < n; d++)
      for (const s of d ? [d, -d] : [0]) {
        let i = want - from + s;
        if (round) i = ((i % n) + n) % n;
        if (i >= 0 && i < n && this.parts[from + i]) return from + i;
      }
    return null;
  }

  /** The picture of a frame. Only a few stay unpacked: each is a megabyte or more once it is. */
  picture(frame: number): Promise<ImageBitmap | null> {
    let p = this.pictures.get(frame);
    if (p) this.pictures.delete(frame);
    else {
      const part = this.parts[frame];
      p = part ? createImageBitmap(part).catch(() => null) : Promise.resolve(null);
    }
    this.pictures.set(frame, p);
    if (this.pictures.size > KEEP_UNPACKED) {
      const [old, was] = this.pictures.entries().next().value!;
      this.pictures.delete(old);
      void was.then((b) => b?.close());
    }
    return p;
  }

  /** Lets go of everything, and of the rest of the download. */
  drop() {
    this.stopper.abort();
    for (const p of this.pictures.values()) void p.then((b) => b?.close());
    this.pictures.clear();
    this.parts = [];
  }
}

const KEEP_UNPACKED = 12;

/** A phone on a slow or metered line plays a keepsake only when it is touched. */
export function thrifty(): boolean {
  const c = (navigator as { connection?: { saveData?: boolean; effectiveType?: string } }).connection;
  return !!c && (!!c.saveData || /2g|3g/.test(c.effectiveType ?? ""));
}
