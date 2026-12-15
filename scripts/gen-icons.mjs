import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

const outDir = path.resolve('src-tauri/icons');
fs.mkdirSync(outDir, { recursive: true });

// CRC32 table for PNG chunks
const crcTable = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) {
    c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  }
  crcTable[n] = c >>> 0;
}

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = crcTable[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, 'ascii');
  const crcBuf = Buffer.alloc(4);
  const combined = Buffer.concat([typeBuf, data]);
  crcBuf.writeUInt32BE(crc32(combined), 0);
  return Buffer.concat([len, combined, crcBuf]);
}

function encodePng(width, height, rgba) {
  const raw = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) {
    const rowStart = y * (width * 4 + 1);
    raw[rowStart] = 0; // filter None
    rgba.copy(raw, rowStart + 1, y * width * 4, (y + 1) * width * 4);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const idat = zlib.deflateSync(raw, { level: 9 });
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk('IHDR', ihdr),
    chunk('IDAT', idat),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

function blend(dst, idx, r, g, b, a) {
  const sa = a / 255;
  const da = dst[idx + 3] / 255;
  const outA = sa + da * (1 - sa);
  if (outA <= 0) return;
  dst[idx] = Math.round((r * sa + dst[idx] * da * (1 - sa)) / outA);
  dst[idx + 1] = Math.round((g * sa + dst[idx + 1] * da * (1 - sa)) / outA);
  dst[idx + 2] = Math.round((b * sa + dst[idx + 2] * da * (1 - sa)) / outA);
  dst[idx + 3] = Math.round(outA * 255);
}

function renderIcon(size) {
  const buf = Buffer.alloc(size * size * 4);
  const cx = size / 2;
  const cy = size / 2;
  const radius = size * 0.22;
  const margin = size * 0.04;
  const x0 = margin;
  const y0 = margin;
  const x1 = size - margin;
  const y1 = size - margin;

  // 1. Rounded dark slate-navy squircle background + subtle gold border
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const px = x + 0.5;
      const py = y + 0.5;
      const dx = Math.max(x0 + radius - px, 0, px - (x1 - radius));
      const dy = Math.max(y0 + radius - py, 0, py - (y1 - radius));
      const dist = Math.hypot(dx, dy) - radius;
      const idx = (y * size + x) * 4;
      if (dist <= 0.8) {
        const cov = Math.max(0, Math.min(1, 0.8 - dist));
        const t = (px + py) / (2 * size);
        let r = Math.round(11 + t * 14);
        let g = Math.round(16 + t * 20);
        let b = Math.round(28 + t * 34);
        // Subtle outer ring highlight
        if (dist > -size * 0.032) {
          r = Math.round(r * 0.5 + 245 * 0.5);
          g = Math.round(g * 0.5 + 158 * 0.5);
          b = Math.round(b * 0.5 + 11 * 0.5);
        }
        buf[idx] = r;
        buf[idx + 1] = g;
        buf[idx + 2] = b;
        buf[idx + 3] = Math.round(cov * 255);
      }
    }
  }

  // 2. Outer golden pentagon / ring motif (WuXing 5-factor ring)
  const ringR = size * 0.34;
  const ringW = Math.max(1.2, size * 0.025);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const d = Math.abs(Math.hypot(x + 0.5 - cx, y + 0.5 - cy) - ringR);
      if (d < ringW) {
        const a = Math.round(Math.max(0, 1 - d / ringW) * 140);
        blend(buf, (y * size + x) * 4, 245, 184, 75, a);
      }
    }
  }

  // 3. Draw 5 rising candlestick bars inside (A-share red bullish & green pullback)
  const bars = [
    { rx: 0.25, low: 0.68, high: 0.48, open: 0.63, close: 0.53, color: [240, 68, 56] },
    { rx: 0.375, low: 0.60, high: 0.39, open: 0.55, close: 0.43, color: [240, 68, 56] },
    { rx: 0.50, low: 0.56, high: 0.40, open: 0.45, close: 0.51, color: [22, 163, 74] },
    { rx: 0.625, low: 0.54, high: 0.32, open: 0.50, close: 0.36, color: [240, 68, 56] },
    { rx: 0.75, low: 0.42, high: 0.21, open: 0.37, close: 0.25, color: [245, 184, 75] },
  ];

  const barW = Math.max(2, Math.round(size * 0.075));
  const wickW = Math.max(1, Math.round(size * 0.02));
  for (const b of bars) {
    const bx = Math.round(b.rx * size);
    const wy0 = Math.round(b.high * size);
    const wy1 = Math.round(b.low * size);
    for (let y = wy0; y <= wy1; y++) {
      for (let dx = -Math.floor(wickW / 2); dx <= Math.floor(wickW / 2); dx++) {
        const x = bx + dx;
        if (x >= 0 && x < size && y >= 0 && y < size) {
          blend(buf, (y * size + x) * 4, b.color[0], b.color[1], b.color[2], 235);
        }
      }
    }
    const by0 = Math.round(Math.min(b.open, b.close) * size);
    const by1 = Math.round(Math.max(b.open, b.close) * size);
    for (let y = by0; y <= by1; y++) {
      for (let dx = -Math.floor(barW / 2); dx <= Math.floor(barW / 2); dx++) {
        const x = bx + dx;
        if (x >= 0 && x < size && y >= 0 && y < size) {
          blend(buf, (y * size + x) * 4, b.color[0], b.color[1], b.color[2], 255);
        }
      }
    }
  }

  return buf;
}

function buildIco(pngBuffers) {
  // Windows ICO container embedding PNG images (Vista+ standard)
  const count = pngBuffers.length;
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0); // reserved
  header.writeUInt16LE(1, 2); // icon type
  header.writeUInt16LE(count, 4);

  const entries = [];
  let offset = 6 + count * 16;
  for (const { size, data } of pngBuffers) {
    const entry = Buffer.alloc(16);
    entry[0] = size >= 256 ? 0 : size;
    entry[1] = size >= 256 ? 0 : size;
    entry[2] = 0;
    entry[3] = 0;
    entry.writeUInt16LE(1, 4); // planes
    entry.writeUInt16LE(32, 6); // bpp
    entry.writeUInt32LE(data.length, 8);
    entry.writeUInt32LE(offset, 12);
    entries.push(entry);
    offset += data.length;
  }
  return Buffer.concat([header, ...entries, ...pngBuffers.map((p) => p.data)]);
}

const p32 = encodePng(32, 32, renderIcon(32));
const p48 = encodePng(48, 48, renderIcon(48));
const p128 = encodePng(128, 128, renderIcon(128));
const p256 = encodePng(256, 256, renderIcon(256));

fs.writeFileSync(path.join(outDir, '32x32.png'), p32);
fs.writeFileSync(path.join(outDir, '128x128.png'), p128);
fs.writeFileSync(path.join(outDir, '128x128@2x.png'), p256);
fs.writeFileSync(path.join(outDir, 'icon.png'), p256);
fs.writeFileSync(
  path.join(outDir, 'icon.ico'),
  buildIco([
    { size: 32, data: p32 },
    { size: 48, data: p48 },
    { size: 128, data: p128 },
    { size: 256, data: p256 },
  ])
);

console.log('Generated icons in', outDir);
