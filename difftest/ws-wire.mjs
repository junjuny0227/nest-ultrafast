// The frames of RFC 6455 as ws.mjs and its controls read them.

/** The complete frames at the start of `bytes`, each with the `bytes` it was, and what is left. */
export function splitFrames(bytes) {
  const frames = [];
  let at = 0;
  while (bytes.length - at >= 2) {
    const masked = (bytes[at + 1] & 0x80) !== 0;
    let length = bytes[at + 1] & 0x7f;
    let start = at + 2;
    if (length === 126) {
      if (bytes.length < start + 2) break;
      length = bytes.readUInt16BE(start);
      start += 2;
    } else if (length === 127) {
      if (bytes.length < start + 8) break;
      length = Number(bytes.readBigUInt64BE(start));
      start += 8;
    }
    const key = masked ? bytes.subarray(start, start + 4) : null;
    if (masked) start += 4;
    if (bytes.length < start + length) break;
    const payload = Buffer.from(bytes.subarray(start, start + length));
    if (key) payload.forEach((byte, i) => { payload[i] = byte ^ key[i & 3]; });
    frames.push({ fin: (bytes[at] & 0x80) !== 0, rsv: (bytes[at] >> 4) & 7, opcode: bytes[at] & 15, masked, payload, bytes: bytes.subarray(at, start + length) });
    at = start + length;
  }
  return { frames, rest: bytes.subarray(at) };
}
