// The subset of TOML that corpus/real/apps.toml uses: comments, [[app]] tables, and
// `key = value` lines whose value is a "string", an integer, true/false or a one-line
// array of strings.

import fs from 'node:fs';

export function readToml(file) {
  const document = {};
  let table = null;
  const lines = fs.readFileSync(file, 'utf8').split('\n');
  lines.forEach((raw, index) => {
    const line = raw.trim();
    if (line === '' || line.startsWith('#')) return;
    const header = /^\[\[([A-Za-z_]+)\]\]$/.exec(line);
    if (header) {
      table = {};
      (document[header[1]] ??= []).push(table);
      return;
    }
    const pair = /^([A-Za-z_]+)\s*=\s*(.+)$/.exec(line);
    if (!pair || table === null) throw new Error(`${file}:${index + 1}: cannot read ${JSON.stringify(raw)}`);
    table[pair[1]] = value(pair[2], `${file}:${index + 1}`);
  });
  return document;
}

function value(text, where) {
  if (text === 'true' || text === 'false') return text === 'true';
  if (/^-?\d+$/.test(text)) return Number(text);
  // A basic TOML string and a JSON string share their escapes for what the file uses.
  if (text.startsWith('"') || text.startsWith('[')) {
    try {
      return JSON.parse(text);
    } catch {
      // fall through
    }
  }
  throw new Error(`${where}: unsupported value ${text}`);
}
