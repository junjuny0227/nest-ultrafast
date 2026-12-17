// The oracle of `tests/file_type.rs`: generates inputs, asks the installed file-type
// (`(await fileTypeFromBuffer(input))?.mime`, a throw read as undefined, as Nest's
// FileTypeValidator reads it) and writes `[u32 LE length][bytes][u8 length][mime]`
// records to the file named by argv[2]. Prints the input counts as JSON.
//
// Inputs:
// 1. every `this.check`/`this.checkString` call of file-type's source/index.js, found
//    with the TypeScript parser (the counts are asserted), placed at its offset together
//    with the checks of the `if` tests that lead to it: exact, every truncation
//    0..len+2, single-byte flips, random fills and random tails of 4..40,000 bytes;
// 2. structured generators for the deep readers (TIFF, PNG, EBML, ASF, ID3, BOM, ASAR,
//    tar, ISO 9660, gzip, OGG, ar/deb, JPEG 2000, ftyp, dwg, WebVTT, CAFEBABE);
// 3. seeded random bytes and short zero-heavy inputs (the imprecise chain);
// 4. real files: sample 29's JPEG and package.json, and files built here.
import {readFileSync, writeFileSync, existsSync} from 'node:fs';
import {createRequire} from 'node:module';
import {gzipSync} from 'node:zlib';
import {fileURLToPath, pathToFileURL} from 'node:url';
import path from 'node:path';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../..');
const require = createRequire(path.join(root, 'package.json'));
const ts = require('typescript');
const fileTypeDir = path.join(root, 'node_modules/file-type');
const {fileTypeFromBuffer} = await import(pathToFileURL(path.join(fileTypeDir, 'source/index.js')));
const {stringToBytes} = await import(pathToFileURL(path.join(fileTypeDir, 'source/tokens.js')));
const version = JSON.parse(readFileSync(path.join(fileTypeDir, 'package.json'), 'utf8')).version;
if (version !== '22.3.0') {
	throw new Error(`file-type ${version} installed, the port is of 22.3.0`);
}

// Seeded generator (mulberry32), so a failure reproduces.
let seed = 0x5EED_F17E;
function random() {
	seed = (seed + 0x6D_2B_79_F5) | 0;
	let t = seed;
	t = Math.imul(t ^ (t >>> 15), t | 1);
	t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
	return ((t ^ (t >>> 14)) >>> 0) / 4_294_967_296;
}

const randomBytes = n => Uint8Array.from({length: n}, () => Math.floor(random() * 256));
const bytes = (...parts) => {
	const out = [];
	for (const part of parts) {
		if (typeof part === 'string') {
			out.push(...Buffer.from(part, 'latin1'));
		} else if (typeof part === 'number') {
			out.push(part);
		} else {
			out.push(...part);
		}
	}

	return Uint8Array.from(out);
};

const inputs = [];
const counts = {};
function add(group, input) {
	inputs.push(input instanceof Uint8Array ? input : Uint8Array.from(input));
	counts[group] = (counts[group] ?? 0) + 1;
}

// 1. Signatures from the parsed source.
function parse(file) {
	return ts.createSourceFile(file, readFileSync(file, 'utf8'), ts.ScriptTarget.Latest, true);
}

const indexSource = parse(path.join(fileTypeDir, 'source/index.js'));
const checks = [];
let returnSites = 0;
function visit(node) {
	if (ts.isPropertyAssignment(node) && node.name.getText() === 'ext') {
		returnSites++;
	}

	if (
		ts.isCallExpression(node)
		&& ts.isPropertyAccessExpression(node.expression)
		&& node.expression.expression.kind === ts.SyntaxKind.ThisKeyword
		&& ['check', 'checkString'].includes(node.expression.name.text)
		// Not the `this.check(stringToBytes(..))` inside `checkString` itself.
		&& !ts.isCallExpression(node.arguments[0])
	) {
		checks.push(node);
	}

	ts.forEachChild(node, visit);
}

visit(indexSource);
let detectorReturnSites = 0;
for (const detector of ['zip', 'ebml', 'asf', 'png']) {
	const source = parse(path.join(fileTypeDir, `source/detectors/${detector}.js`));
	const walk = node => {
		if (ts.isPropertyAssignment(node) && node.name.getText() === 'ext') {
			detectorReturnSites++;
		}

		ts.forEachChild(node, walk);
	};

	walk(source);
}

const EXPECTED = {checks: 195, returnSites: 167, detectorReturnSites: 43};
const measured = {checks: checks.length, returnSites, detectorReturnSites};
for (const key of Object.keys(EXPECTED)) {
	if (EXPECTED[key] !== measured[key]) {
		throw new Error(`file-type source: ${key} ${measured[key]}, expected ${EXPECTED[key]}`);
	}
}

const contains = (outer, inner) => inner.pos >= outer.pos && inner.end <= outer.end;
const strip = node => ts.isParenthesizedExpression(node) ? strip(node.expression) : node;
function satisfying(expression, target) {
	expression = strip(expression);
	if (ts.isBinaryExpression(expression)) {
		const operator = expression.operatorToken.kind;
		if (operator === ts.SyntaxKind.AmpersandAmpersandToken) {
			return [...satisfying(expression.left, target), ...satisfying(expression.right, target)];
		}

		if (operator === ts.SyntaxKind.BarBarToken) {
			return target && contains(expression.right, target) && !contains(expression.left, target)
				? satisfying(expression.right, target)
				: satisfying(expression.left, target);
		}

		return [];
	}

	if (checks.includes(expression)) {
		return [expression];
	}

	return target && contains(expression, target) ? [target] : [];
}

function literalOf(node, name) {
	// The value of `name` in an options object literal, `offset` read as 0 (scanMpeg).
	if (!node || !ts.isObjectLiteralExpression(node)) {
		return undefined;
	}

	for (const property of node.properties) {
		if (property.name?.getText() !== name) {
			continue;
		}

		if (ts.isShorthandPropertyAssignment(property)) {
			return name === 'encoding' ? 'utf-16le' : 0;
		}

		const value = property.initializer;
		if (ts.isNumericLiteral(value)) {
			return Number(value.text);
		}

		if (ts.isStringLiteral(value)) {
			return value.text;
		}

		if (ts.isBinaryExpression(value)) {
			return Number(value.right.getText());
		}

		return 0;
	}
}

function placements(call) {
	// [{offset, bytes}] alternatives for one check call (`char7` gives several).
	const [header, options] = call.arguments;
	const offset = literalOf(options, 'offset') ?? 0;
	if (ts.isArrayLiteralExpression(header)) {
		return [{offset, bytes: header.elements.map(element => Number(element.getText()))}];
	}

	const encoding = literalOf(options, 'encoding');
	if (ts.isStringLiteral(header) || ts.isNoSubstitutionTemplateLiteral(header)) {
		return [{offset, bytes: stringToBytes(header.text, encoding)}];
	}

	if (ts.isTaggedTemplateExpression(header)) {
		return [{offset, bytes: stringToBytes(header.template.rawText, encoding)}];
	}

	// `['\n', '\r', '\t', ' ', '\0'].some(char7 => this.checkString(char7, {offset: 6}))`
	const array = call.parent.parent.expression.expression;
	return array.elements.map(element => ({offset, bytes: stringToBytes(element.text)}));
}

function apply(buffer, {offset, bytes: header}) {
	for (const [index, byte] of header.entries()) {
		buffer[offset + index] = byte;
	}
}

let signatureCount = 0;
for (const call of checks) {
	const leading = [];
	for (let node = call.parent; node; node = node.parent) {
		if (ts.isIfStatement(node)) {
			if (contains(node.expression, call)) {
				leading.push(...satisfying(node.expression, call).filter(other => other !== call));
			} else if (contains(node.thenStatement, call)) {
				leading.push(...satisfying(node.expression, undefined));
			}
		}
	}

	// Outer tests first, the call's own `&&` partners last.
	const prefix = leading.reverse().flatMap(other => placements(other).slice(0, 1));
	for (const placement of placements(call)) {
		signatureCount++;
		const length = Math.max(placement.offset + placement.bytes.length, ...prefix.map(p => p.offset + p.bytes.length));
		const base = new Uint8Array(length);
		for (const other of prefix) {
			apply(base, other);
		}

		apply(base, placement);
		add('signature', base);
		for (let k = 0; k <= length + 2; k++) {
			const truncated = new Uint8Array(k);
			truncated.set(base.subarray(0, Math.min(k, length)));
			add('signature truncation', truncated);
		}

		for (let index = 0; index < length; index++) {
			for (const flip of [0xFF, 0x01, 0x80]) {
				const flipped = Uint8Array.from(base);
				flipped[index] ^= flip;
				add('signature flip', flipped);
			}
		}

		for (const tail of [4, 32, 256, 512, 4100, 40_000]) {
			add('signature tail', bytes(base, randomBytes(tail)));
		}

		for (let fill = 0; fill < 3; fill++) {
			const filled = randomBytes(Math.max(length, 300));
			for (const other of prefix) {
				apply(filled, other);
			}

			apply(filled, placement);
			add('signature random fill', filled);
		}
	}
}

// 2. Structured generators.
const u16 = (value, be) => be ? [value >> 8 & 0xFF, value & 0xFF] : [value & 0xFF, value >> 8 & 0xFF];
const u32 = (value, be) => {
	const out = [value >>> 24 & 0xFF, value >>> 16 & 0xFF, value >>> 8 & 0xFF, value & 0xFF];
	return be ? out : out.reverse();
};

function withTruncations(group, input) {
	add(group, input);
	for (let k = 0; k < input.length; k++) {
		add(`${group} truncation`, input.subarray(0, k));
	}
}

// TIFF
for (const be of [false, true]) {
	const magic = be ? [0x4D, 0x4D] : [0x49, 0x49];
	for (const version of [42, 43, 41, 0]) {
		for (const ifdOffset of [0, 5, 6, 7, 8, 16, 100, 4095, 70_000, 0xFFFF_FFFF]) {
			for (const tags of [[], [256], [50_341], [256, 50_706], Array.from({length: 512}, () => 256), Array.from({length: 513}, () => 50_341)]) {
				const ifd = [...u16(tags.length, be), ...tags.flatMap(tag => [...u16(tag, be), ...Array.from({length: 10}, () => 0)])];
				const head = [...magic, ...u16(version, be), ...u32(ifdOffset, be)];
				const body = new Uint8Array(Math.max(ifdOffset < 70_000 ? ifdOffset : 0, 8) + ifd.length);
				body.set(head);
				if (ifdOffset >= 8 && ifdOffset < 70_000) {
					body.set(ifd, ifdOffset);
				}

				add('tiff', body);
				add('tiff', body.subarray(0, Math.max(9, body.length - 7)));
			}
		}

		withTruncations('tiff', bytes(magic, u16(42, be), u32(8, be), 'CR', [0, 0]));
		for (const [id1, id2] of [[0x1C, 0xFE], [0x1F, 0x0B], [0x1C, 0x0B]]) {
			add('tiff', bytes(magic, u16(42, be), u32(8, be), u16(id1, be), u16(id2, be), randomBytes(20)));
		}
	}
}

// PNG
const chunk = (type, length, data = new Uint8Array(Math.max(0, Math.min(length, 64)))) => bytes(u32(length >>> 0, true), type, data, [0, 0, 0, 0]);
const pngSignature = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
for (const chunks of [
	[chunk('IHDR', 13), chunk('IDAT', 10)],
	[chunk('IHDR', 13), chunk('acTL', 8), chunk('IDAT', 10)],
	[chunk('IHDR', 13), chunk('tEXt', 5), chunk('acTL', 8)],
	[chunk('IHDR', 12), chunk('IDAT', 10)],
	[chunk('CgBI', 4), chunk('IHDR', 13), chunk('acTL', 8)],
	[chunk('tEXt', 4), chunk('IHDR', 13)],
	[chunk('IHDR', 13), chunk('tEXt', 0x7FFF_FFFF)],
	[chunk('IHDR', 13), chunk('tEXt', 0x8000_0000)],
	[chunk('IHDR', 13), chunk('tEXt', 1000)],
	[chunk('IHDR', 13), ...Array.from({length: 600}, () => chunk('tEXt', 0)), chunk('acTL', 8)],
	[chunk('IHDR', 13), chunk('IEND', 0)],
]) {
	withTruncations('png', bytes(pngSignature, ...chunks));
}

// EBML
function vint(value, width) {
	const out = [];
	for (let index = width - 1; index >= 0; index--) {
		out.push(Math.floor(value / (2 ** (8 * index))) & 0xFF);
	}

	out[0] |= 0x80 >> (width - 1);
	return out;
}

for (const docType of ['webm', 'matroska', 'webm\0x', '\u00EF\u00BB\u00BFwebm', 'mkv', '', 'x'.repeat(65), 'w\u00E9bm']) {
	for (const width of [1, 2, 4, 8]) {
		const doc = bytes([0x42, 0x82], vint(docType.length, width), docType);
		for (const prefix of [[], [0x42, 0x86, 0x81, 0x01], bytes([0xEC], vint(3, 1), [0, 0, 0])]) {
			const children = bytes(prefix, doc);
			for (const rootLength of [children.length, children.length - 1, 2, 0, 1000]) {
				withTruncations('ebml', bytes([0x1A, 0x45, 0xDF, 0xA3], vint(Math.max(rootLength, 0), width), children));
			}
		}
	}
}

add('ebml', bytes([0x1A, 0x45, 0xDF, 0xA3, 0x00, 0, 0, 0, 0, 0, 0, 0, 5], [0x42, 0x82, 0x84], 'webm'));
add('ebml', bytes([0x1A, 0x45, 0xDF, 0xA3, 0x88], randomBytes(40)));

// ASF
const asfHeader = [0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C];
const streamProperties = [0x91, 0x07, 0xDC, 0xB7, 0xB7, 0xA9, 0xCF, 0x11, 0x8E, 0xE6, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65];
const audio = [0x40, 0x9E, 0x69, 0xF8, 0x4D, 0x5B, 0xCF, 0x11, 0xA8, 0xFD, 0x00, 0x80, 0x5F, 0x5C, 0x44, 0x2B];
const video = [0xC0, 0xEF, 0x19, 0xBC, 0x4D, 0x5B, 0xCF, 0x11, 0xA8, 0xFD, 0x00, 0x80, 0x5F, 0x5C, 0x44, 0x2B];
const u64 = value => {
	const out = [];
	let big = BigInt(value);
	for (let index = 0; index < 8; index++) {
		out.push(Number(big & 0xFFn));
		big >>= 8n;
	}

	return out;
};

for (const objects of [
	[bytes(streamProperties, u64(24 + 16 + 8), audio, randomBytes(8))],
	[bytes(streamProperties, u64(24 + 16 + 8), video, randomBytes(8))],
	[bytes(streamProperties, u64(24 + 16 + 8), randomBytes(16), randomBytes(8))],
	[bytes(randomBytes(16), u64(24 + 4), randomBytes(4)), bytes(streamProperties, u64(64), audio, randomBytes(24))],
	[bytes(randomBytes(16), u64(23), randomBytes(4))],
	[bytes(randomBytes(16), u64(24), randomBytes(4))],
	[bytes(randomBytes(16), u64(10_000), randomBytes(4))],
	[bytes(randomBytes(16), u64(2n ** 63n), randomBytes(4))],
	[bytes(randomBytes(16), u64(2n ** 64n - 1n), randomBytes(4))],
	Array.from({length: 520}, () => bytes(randomBytes(16), u64(24))),
]) {
	withTruncations('asf', bytes(asfHeader, randomBytes(14), ...objects, randomBytes(8)));
}

// ID3 (sync-safe sizes, past EOF, nested), UTF-8 BOM
const syncSafe = size => [size >> 21 & 0x7F, size >> 14 & 0x7F, size >> 7 & 0x7F, size & 0x7F];
const jpeg = bytes([0xFF, 0xD8, 0xFF, 0xE0], randomBytes(40));
for (const size of [0, 1, 10, 100, 4096, 300_000]) {
	for (const inner of [jpeg, bytes(''), bytes([0, 0, 1, 0]), bytes([0xEF, 0xBB, 0xBF], jpeg), bytes('ID3', [4, 0, 0], syncSafe(0), jpeg)]) {
		const tag = bytes('ID3', [4, 0, 0], syncSafe(size), new Uint8Array(Math.min(size, 5000)), inner);
		add('id3', tag);
		add('id3', tag.subarray(0, 12));
	}
}

withTruncations('id3', bytes('ID3', [3, 0, 0], [0xFF, 0xFF, 0xFF, 0xFF], jpeg));
for (const depth of [1, 2, 255, 256, 257, 300]) {
	add('id3 nested', bytes(...Array.from({length: depth}, () => bytes('ID3', [4, 0, 0], syncSafe(0))), jpeg));
	add('bom', bytes(...Array.from({length: depth}, () => [0xEF, 0xBB, 0xBF]), jpeg));
	add('bom', bytes(...Array.from({length: depth}, () => [0xEF, 0xBB, 0xBF])));
	add('bom', bytes(...Array.from({length: depth}, () => [0xEF, 0xBB, 0xBF]), [0, 0, 1, 0]));
}

// ASAR/Pickle
for (const json of ['{"files":{}}', '{"files":0}', '{"files":""}', '{"files":"x"}', '{"files":[]}', '{"files":null}', '{"files":-0}', '{"files":1e3}',
	'null', '[]', '"files"', '{"files":{}', '{"a":1,"files":true}', '{"files":true,"files":false}', '{"__proto__":{"files":1}}', ' \t\n{"files":{}} ',
	'\u00EF\u00BB\u00BF{"files":{}}', '{"files":"\u00FF"}', '{\'files\':1}', '{"files":01}', '{"files":{}}\u0000', '{"f\\u0069les":1}']) {
	const text = Buffer.from(json, 'latin1');
	for (const jsonSize of [text.length, text.length + 1, text.length - 1, 12, 13, 240, 241, 4084, 4085]) {
		add('asar', bytes([4, 0, 0, 0], randomBytes(8), u32(jsonSize, false), text, randomBytes(4)));
		add('asar', bytes([4, 0, 0, 0], randomBytes(8), u32(jsonSize, false), text));
	}
}

// tar
function tarHeader({magic = 'ustar\u000000', checksum, sumText, mutate}) {
	const header = new Uint8Array(512);
	header.set(Buffer.from('file.txt'));
	header.set(Buffer.from('0000644\u0000'), 100);
	header.set(Buffer.from(magic, 'latin1'), 257);
	header.fill(0x20, 148, 156);
	mutate?.(header);
	const sum = header.reduce((a, b) => a + b, 0);
	header.set(Buffer.from(sumText ?? `${(checksum ?? sum).toString(8).padStart(6, '0')}\u0000 `, 'latin1'), 148);
	return header;
}

for (const options of [{}, {magic: 'ustar  \u0000'}, {magic: ''}, {magic: '', checksum: 1}, {magic: 'ustar!'},
	{magic: '', sumText: '  1234'}, {magic: '', sumText: '\u00EF\u00BB\u00BF12'}, {magic: '', sumText: '-1'}, {magic: '', sumText: 'xyz'}]) {
	const header = tarHeader(options);
	add('tar', header);
	add('tar', bytes(header, randomBytes(1000)));
	add('tar', header.subarray(0, 300));
}

for (let sum = 0; sum < 40; sum++) {
	// Zeros at 257 and a checksum field read in many forms.
	const header = new Uint8Array(512);
	header[0] = sum;
	header.set(Buffer.from(['  ', '\t', '+', '-', '0o', '\u00A0'][sum % 6] + (256 + sum + 0x20 * 8 - 256).toString(8), 'latin1'), 148);
	add('tar', header);
}

// ISO 9660
for (const size of [32_773, 32_774, 40_000]) {
	for (const image of [randomBytes(size), new Uint8Array(size)]) {
		// One byte short of the identifier keeps only what fits.
		image.set(Buffer.from('CD001').subarray(0, size - 32_769), 32_769);
		add('iso', image);
	}
}

// gzip (all application/gzip: corrupt, truncated, multi-member, tar inside)
const tarFile = bytes(tarHeader({}), new Uint8Array(1024));
for (const payload of [Buffer.from('hello'), tarFile, randomBytes(5000), Buffer.alloc(0)]) {
	const gz = gzipSync(payload);
	withTruncations('gzip', gz);
	add('gzip', bytes(gz, gz));
	for (let index = 3; index < gz.length; index += 7) {
		const corrupt = Uint8Array.from(gz);
		corrupt[index] ^= 0x55;
		add('gzip corrupt', corrupt);
	}
}

add('gzip', bytes([0xEF, 0xBB, 0xBF], gzipSync(tarFile)));

// OGG, ar/deb (ascii & 0x7F), JPEG 2000, ftyp brands, dwg, WebVTT, CAFEBABE
for (const type of ['OpusHead', '\u0080theora', '\u0001video\u0000', '\u007FFLAC', 'Speex  ', '\u0001vorbis', 'nothing!']) {
	withTruncations('ogg', bytes('OggS', randomBytes(24), type));
}

for (const name of ['debian-binary', 'debian-binarx']) {
	withTruncations('ar', bytes('!<arch>\n', name, randomBytes(4)));
	add('ar', bytes('!<arch>\n', [...Buffer.from(name)].map(byte => byte | 0x80)));
}

for (const type of ['jp2 ', 'jpx ', 'jpm ', 'mjp2', 'jp3 ']) {
	withTruncations('jp2', bytes([0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20, 0x0D, 0x0A, 0x87, 0x0A], randomBytes(8), type));
	add('jp2', bytes([0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20, 0x0D, 0x0A, 0x87, 0x0A], randomBytes(8), [...Buffer.from(type)].map(byte => byte | 0x80)));
}

for (const brand of ['avif', 'avis', 'mif1', 'msf1', 'heic', 'heix', 'hevc', 'hevx', 'qt  ', 'M4V ', 'M4VH', 'M4VP', 'M4P ', 'M4B ', 'M4A ', 'F4V ', 'F4P ', 'F4A ', 'F4B ', 'crx ',
	'3gp4', '3g2a', '3g  ', 'isom', 'qt\u0000\u0000', '\u0000qt ', 'q\u0000t ', ' qt ', '\u00A0qt\u00A0', 'qt\u0085 ', '\u0020avi', 'avif', '\u0001abc', 'Mp42']) {
	add('ftyp', bytes([0, 0, 0, 0x18], 'ftyp', brand, randomBytes(12)));
	add('ftyp', bytes([0, 0, 0, 0x18], 'ftyp', brand));
}

for (const version of ['1000', '1050', '1018', '0999', '1051', '10a5', '+100', ' 100', '9999']) {
	add('dwg', bytes('AC', version, randomBytes(4)));
}

for (const next of ['\n', '\r', '\t', ' ', '\u0000', 'x', '']) {
	add('vtt', bytes('WEBVTT', next));
}

for (const [count, major] of [[0, 30], [0, 31], [1, 0], [30, 0], [31, 0], [31, 52], [0x1_00_00, 0]]) {
	add('cafebabe', bytes([0xCA, 0xFE, 0xBA, 0xBE], u32(count, true)));
	add('cafebabe', bytes([0xCA, 0xFE, 0xBA, 0xBE], u16(count >>> 16, true), u16(major, true)));
}

// 3. Random and zero-heavy inputs.
for (let index = 0; index < 3000; index++) {
	add('random', randomBytes(Math.floor(random() * 700)));
}

for (let index = 0; index < 2000; index++) {
	const input = new Uint8Array(Math.floor(random() * 40));
	for (let k = 0; k < input.length; k++) {
		if (random() < 0.2) {
			input[k] = [1, 2, 0xBA, 0xB3, 0xFF, 0xE0][Math.floor(random() * 6)];
		}
	}

	add('zero-heavy', input);
}

const alphabet = [0x00, 0x01, 0x02, 0xBA, 0xB3, 0xFF, 0xFE, 0xE0, 0xF2, 0x47, 0x1C];
for (const length of [2, 3, 4]) {
	const total = alphabet.length ** length;
	for (let n = 0; n < total; n++) {
		const input = [];
		for (let k = 0, m = n; k < length; k++, m = Math.floor(m / alphabet.length)) {
			input.push(alphabet[m % alphabet.length]);
		}

		add('short', input);
	}
}

for (let first = 0; first < 256; first++) {
	for (const second of [0x00, 0x10, 0x12, 0xE2, 0xF3, 0xFA, 0xFB, 0xFF]) {
		add('mpeg', [first === 0 ? 0xFF : first, second, first, 0x90]);
		add('mpeg', [0xFF, first, second, first]);
	}
}

// 4. Real files.
const sample = path.join(root, 'difftest/apps/sample-29-file-upload');
for (const file of ['resources/nestjs.jpg', 'package.json']) {
	if (existsSync(path.join(sample, file))) {
		add('real', readFileSync(path.join(sample, file)));
	}
}

add('real', bytes('GIF89a', u16(1, false), u16(1, false), [0x80, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF], '!\u00F9\u0004\u0001\u0000\u0000\u0000\u0000,\u0000\u0000\u0000\u0000\u0001\u0000\u0001\u0000\u0000\u0002\u0002D\u0001\u0000;'));
add('real', bytes('RIFF', u32(26, false), 'WEBPVP8L', u32(14, false), randomBytes(14)));
add('real', bytes('%PDF-1.7\n%\u00E2\u00E3\u00CF\u00D3\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n'));
add('real', bytes('ID3', [4, 0, 0], syncSafe(20), new Uint8Array(20), [0xFF, 0xFB, 0x90, 0x64], randomBytes(400)));
add('real', bytes(u32(24, true), 'ftypisom', u32(512, true), 'isomiso2', u32(8, true), 'free', u32(16, true), 'mdat', randomBytes(8)));
add('real', bytes(u32(20, true), 'ftypqt  ', u32(0, true), 'qt  ', u32(8, true), 'wide'));
add('real', bytes(u32(24, true), 'ftypheic', u32(0, true), 'mif1heic', randomBytes(64)));
add('real', bytes([0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81, 0x01, 0x42, 0xF7, 0x81, 0x01, 0x42, 0xF2, 0x81, 0x04, 0x42, 0xF3, 0x81, 0x08, 0x42, 0x82, 0x84], 'webm', [0x42, 0x87, 0x81, 0x04, 0x42, 0x85, 0x81, 0x02], randomBytes(100)));
add('real', bytes([0x1A, 0x45, 0xDF, 0xA3, 0xA3, 0x42, 0x86, 0x81, 0x01, 0x42, 0xF7, 0x81, 0x01, 0x42, 0xF2, 0x81, 0x04, 0x42, 0xF3, 0x81, 0x08, 0x42, 0x82, 0x88], 'matroska', [0x42, 0x87, 0x81, 0x04, 0x42, 0x85, 0x81, 0x02], randomBytes(100)));
add('real', bytes(pngSignature, chunk('IHDR', 13), chunk('IDAT', 12), chunk('IEND', 0)));
add('real', bytes(pngSignature, chunk('IHDR', 13), chunk('acTL', 8), chunk('fcTL', 26), chunk('IDAT', 12), chunk('IEND', 0)));
add('real', tarFile);
add('real', gzipSync(tarFile));
add('real', gzipSync(Buffer.from('text')));

// Ask file-type.
const records = [];
for (const input of inputs) {
	let mime = '';
	try {
		mime = (await fileTypeFromBuffer(input))?.mime ?? '';
	} catch {}

	const head = Buffer.alloc(4);
	head.writeUInt32LE(input.length);
	records.push(head, input, Buffer.from([mime.length]), Buffer.from(mime, 'latin1'));
}

writeFileSync(process.argv[2], Buffer.concat(records));
console.log(JSON.stringify({node: process.version, fileType: version, ...measured, signatures: signatureCount, inputs: inputs.length, groups: counts}));
