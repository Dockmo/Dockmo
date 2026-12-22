// The 6-digit pairing check code. Same formula as the helper
// (crates/dockmo-core/src/crypto.rs): HMAC-SHA256 keyed with the one-time
// code over length-prefixed parts, first 4 bytes big-endian mod 1,000,000.

const LABEL = new TextEncoder().encode("dockmo-check-v1");

function lengthPrefixed(parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((n, p) => n + 4 + p.length, 0);
  const out = new Uint8Array(total);
  const view = new DataView(out.buffer);
  let off = 0;
  for (const p of parts) {
    view.setUint32(off, p.length);
    out.set(p, off + 4);
    off += 4 + p.length;
  }
  return out;
}

export async function checkCode(
  code: Uint8Array,
  fingerprint: Uint8Array,
  phoneNonce: Uint8Array,
  pcNonce: Uint8Array,
): Promise<string> {
  const key = await crypto.subtle.importKey("raw", code as BufferSource, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const msg = lengthPrefixed([LABEL, fingerprint, phoneNonce, pcNonce]);
  const mac = new Uint8Array(await crypto.subtle.sign("HMAC", key, msg as BufferSource));
  const n = new DataView(mac.buffer).getUint32(0) % 1_000_000;
  return n.toString().padStart(6, "0");
}

/** "123456" -> "123 456" for reading aloud. */
export function spaced(code: string): string {
  return code.length === 6 ? `${code.slice(0, 3)} ${code.slice(3)}` : code;
}
