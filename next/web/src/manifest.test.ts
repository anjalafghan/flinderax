import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import path from "node:path";
import { HEAD_EXTRAS } from "../head-extras";

const root = path.join(import.meta.dir, "..");
const manifest = () =>
  JSON.parse(
    readFileSync(path.join(root, "public/manifest.webmanifest"), "utf8"),
  );

describe("web app manifest (installable on a phone's home screen)", () => {
  test("has what browsers need to offer Install", () => {
    const m = manifest();
    expect(m.name).toBe("joy");
    expect(m.display).toBe("standalone");
    expect(m.start_url).toBe("/");
    expect(m.scope).toBe("/");
    const sizes = m.icons.map((i: { sizes: string }) => i.sizes);
    expect(sizes).toContain("192x192");
    expect(sizes).toContain("512x512");
  });

  test("the icons and share preview have their advertised dimensions", () => {
    const dimensions = (src: string) => {
      const png = readFileSync(path.join(root, "public", src));
      return `${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`;
    };
    for (const icon of manifest().icons as { src: string; sizes: string }[]) {
      expect(dimensions(icon.src), icon.src).toBe(icon.sizes);
    }
    expect(dimensions("apple-touch-icon.png")).toBe("180x180");
    expect(dimensions("badge-96.png")).toBe("96x96");
    expect(dimensions("og-image.png")).toBe("1200x630");
  });

  test("the built page links it and an iOS home-screen icon", () => {
    expect(HEAD_EXTRAS).toContain(
      'rel="manifest" href="/manifest.webmanifest"',
    );
    expect(HEAD_EXTRAS).toContain(
      'rel="apple-touch-icon" href="/apple-touch-icon.png"',
    );
    expect(readFileSync(path.join(root, "build.ts"), "utf8")).toContain(
      "HEAD_EXTRAS",
    );
  });

  test("index.html itself does not name them (the bundler would try to resolve the paths)", () => {
    const html = readFileSync(path.join(root, "index.html"), "utf8");
    expect(html).not.toContain("manifest.webmanifest");
    expect(html).not.toContain("apple-touch-icon");
  });

  test("the service worker does not cache the manifest as an app file", () => {
    const sw = readFileSync(path.join(root, "public/sw.js"), "utf8");
    expect(sw).not.toContain('manifest.webmanifest"');
  });
});
