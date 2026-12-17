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
//    tar, ISO 9660, gzip, OGG, ar/deb, JPEG 2000, ftyp, dwg, WebVTT, CAFEBABE, ZIP);
// 3. seeded random bytes and short zero-heavy inputs (the imprecise chain);
// 4. real files: sample 29's JPEG and package.json, and files built here (images, media,
//    archives, and the ZIP-based documents: docx/xlsx/pptx/odt/epub/jar/apk/...).
import {readFileSync, writeFileSync, existsSync} from 'node:fs';
import {createRequire} from 'node:module';
import {crc32, deflateRawSync, gzipSync} from 'node:zlib';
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
const bytes = (...parts) => new Uint8Array(Buffer.concat(parts.map(part => {
	if (typeof part === 'string') {
		return Buffer.from(part, 'latin1');
	}

	return Buffer.from(typeof part === 'number' ? [part] : part);
})));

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

// ZIP (detectZip + @tokenizer/inflate's ZipHandler): local headers in file order,
// stored/deflate text entries, data descriptors, limits, error table and fallbacks.
const zipEncoder = new TextEncoder();
const asBytes = value => typeof value === 'string' ? zipEncoder.encode(value) : Uint8Array.from(value);
function zipEntry({
	name,
	data = '',
	method = 8,
	flags = 0,
	descriptor = false,
	descriptorSignature = true,
	descriptorSize,
	compressed,
	compressedSize,
	uncompressedSize,
	extra = [],
	signature = 0x04_03_4B_50,
}) {
	const raw = asBytes(data);
	const body = compressed ?? (method === 8 ? deflateRawSync(raw) : raw);
	const nameBytes = asBytes(name);
	const header = bytes(
		u32(signature, false),
		u16(20, false),
		u16(flags | (descriptor ? 8 : 0), false),
		u16(method, false),
		[0, 0, 0, 0],
		u32(crc32(raw), false),
		u32(compressedSize ?? (descriptor ? 0 : body.length), false),
		u32(uncompressedSize ?? (descriptor ? 0 : raw.length), false),
		u16(nameBytes.length, false),
		u16(extra.length, false),
		nameBytes,
		extra,
		body,
	);
	if (!descriptor) {
		return header;
	}

	return bytes(header, descriptorSignature ? u32(0x08_07_4B_50, false) : [], u32(crc32(raw), false), u32(descriptorSize ?? body.length, false), u32(raw.length, false));
}

const centralDirectory = bytes(u32(0x02_01_4B_50, false), new Uint8Array(42));
const endOfCentralDirectory = bytes(u32(0x06_05_4B_50, false), new Uint8Array(18));
const zipOf = (...entries) => bytes(...entries, centralDirectory);

// A real archive (central directory with offsets + end record), as zip tools write it.
function realZip(files) {
	const locals = [];
	const centrals = [];
	let offset = 0;
	for (const {name, data, method = 8} of files) {
		const raw = asBytes(data);
		const body = method === 8 ? deflateRawSync(raw) : raw;
		const nameBytes = asBytes(name);
		const local = bytes(u32(0x04_03_4B_50, false), u16(20, false), u16(0, false), u16(method, false), [0, 0, 0x21, 0x5A], u32(crc32(raw), false), u32(body.length, false), u32(raw.length, false), u16(nameBytes.length, false), u16(0, false), nameBytes, body);
		centrals.push(bytes(u32(0x02_01_4B_50, false), u16(20, false), u16(20, false), u16(0, false), u16(method, false), [0, 0, 0x21, 0x5A], u32(crc32(raw), false), u32(body.length, false), u32(raw.length, false), u16(nameBytes.length, false), u16(0, false), u16(0, false), u16(0, false), u16(0, false), u32(0, false), u32(offset, false), nameBytes));
		locals.push(local);
		offset += local.length;
	}

	const directory = bytes(...centrals);
	return bytes(...locals, directory, u32(0x06_05_4B_50, false), u16(0, false), u16(0, false), u16(files.length, false), u16(files.length, false), u32(directory.length, false), u32(offset, false), u16(0, false));
}

const mimeSwitch = [
	'application/epub+zip', 'application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.text-template',
	'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.spreadsheet-template',
	'application/vnd.oasis.opendocument.presentation', 'application/vnd.oasis.opendocument.presentation-template',
	'application/vnd.oasis.opendocument.graphics', 'application/vnd.oasis.opendocument.graphics-template',
	'application/vnd.openxmlformats-officedocument.presentationml.slideshow', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
	'application/vnd.ms-excel.sheet.macroenabled', 'application/vnd.openxmlformats-officedocument.spreadsheetml.template',
	'application/vnd.ms-excel.template.macroenabled', 'application/vnd.ms-powerpoint.slideshow.macroenabled',
	'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.ms-word.document.macroenabled',
	'application/vnd.openxmlformats-officedocument.wordprocessingml.template', 'application/vnd.ms-word.template.macroenabledtemplate',
	'application/vnd.openxmlformats-officedocument.presentationml.template', 'application/vnd.ms-powerpoint.template.macroenabled',
	'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.ms-powerpoint.presentation.macroenabled',
	'application/vnd.ms-visio.drawing', 'application/vnd.ms-package.3dmanufacturing-3dmodel+xml',
	'application/vnd.ms-excel.sheet.macroenabled.12', 'application/zip', 'text/plain', '',
];
// Text forms of a mime: case, JS whitespace (trim), BOM (TextDecoder), invalid UTF-8,
// full-Unicode lower case (KELVIN SIGN, I WITH DOT). Only code points Node 22 and 26 agree on.
const mimeTexts = mime => [
	mime,
	mime.toUpperCase(),
	` \t\n${mime}\r\n`,
	`\u3000\u00A0${mime}\u2028\uFEFF`,
	`\uFEFF${mime}`,
	`\uFEFF\uFEFF${mime}`,
	`${mime}\u0085`,
	`${mime}\u0000`,
	mime.replaceAll('k', '\u212A'),
	mime.replaceAll('i', '\u0130'),
	mime.toUpperCase().replaceAll('I', '\u0130'),
];
for (const mime of mimeSwitch) {
	for (const text of mimeTexts(mime)) {
		for (const method of [0, 8]) {
			add('zip mimetype', zipOf(zipEntry({name: 'mimetype', data: text, method})));
		}
	}

	add('zip mimetype', zipOf(zipEntry({name: 'mimetype', data: bytes([0xEF, 0xBB, 0xBF], zipEncoder.encode(mime), [0xC3, 0x28]), method: 0})));
	add('zip mimetype', zipOf(zipEntry({name: 'mimetype', data: bytes([0xFF], zipEncoder.encode(mime)), method: 0})));
}

const contentTypes = main => `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/x/document.xml" ContentType="${main}"/></Types>`;
const contentTypeTexts = [
	...mimeSwitch.map(mime => contentTypes(`${mime}.main+xml`)),
	...mimeSwitch.map(mime => contentTypes(mime)),
	contentTypes('APPLICATION/VND.OPENXMLFORMATS-OFFICEDOCUMENT.WORDPROCESSINGML.DOCUMENT.main+xml'),
	contentTypes('application/vnd.openxmlformats-officedocument.wordprocessingml.document.MAIN+XML'),
	contentTypes('application/vnd.ms-pac\u212Aage.3dmanufacturing-3dmodel+xml'),
	'application/vnd.ms-excel.sheet.macroEnabled.main+xml"',
	'no quote before application/epub+zip.main+xml"',
	'ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"',
	'ContentType=\'application/vnd.ms-package.3dmanufacturing-3dmodel+xml\'',
	'"".main+xml"',
	'.main+xml"',
	'',
	'\uFEFF"application/epub+zip.main+xml"',
];
for (const text of contentTypeTexts) {
	for (const method of [0, 8]) {
		add('zip content types', zipOf(zipEntry({name: '[Content_Types].xml', data: text, method})));
		add('zip content types', zipOf(zipEntry({name: 'word/document.xml', data: '<w/>'}), zipEntry({name: '[Content_Types].xml', data: text, method})));
	}
}

// Entry names (each alone, and after an unrelated entry), iWork, OOXML directories.
const names = [
	'META-INF/mozilla.rsa', 'META-INF/MANIFEST.MF', 'META-INF/manifest.mf', 'classes.dex', 'classes2.dex', 'lib/classes12.dex.bak',
	'classesX.dex', 'classes.dexx', 'Classes.dex', 'classes\u0661.dex', 'aclasses.dex', 'classes', 'Index/Document.iwa', 'Index/MasterSlide-1.iwa',
	'Index/Tables/DataList.iwa', 'Index/CalculationEngine.iwa', 'word/document.xml', 'word/', 'ppt/slides/slide1.xml', 'xl/workbook.xml',
	'3D/3dmodel.model', '3D/x.mod', '3d/3dmodel.model', 'Word/document.xml', 'other.txt', '', '\uFEFFmimetype', 'mimetype ', 'mimetype/',
	'\uFEFF[Content_Types].xml', '\uFEFFword/document.xml',
];
for (const name of names) {
	add('zip names', zipOf(zipEntry({name, data: 'application/epub+zip'})));
	add('zip names', zipOf(zipEntry({name: 'readme.txt', data: 'x'}), zipEntry({name, data: 'application/epub+zip'})));
	add('zip names', bytes(zipEntry({name, data: 'application/epub+zip'})));
}

for (const order of [
	['Index/Document.iwa'],
	['Index/Document.iwa', 'Index/MasterSlide-1.iwa'],
	['Index/MasterSlide-1.iwa', 'Index/Document.iwa'],
	['Index/Tables/x.iwa', 'readme', 'Index/Document.iwa'],
	['Index/Document.iwa', 'Index/CalculationEngine.iwa'],
	['Index/CalculationEngine.iwa', 'Index/Document.iwa', 'Index/Tables/x'],
	['word/a.xml', 'ppt/b.xml', 'xl/c.xml'],
	['xl/c.xml', 'ppt/b.xml'],
	['3D/a.model', 'xl/c.xml'],
	['word/a.xml', '[Content_Types].xml'],
	['[Content_Types].xml', 'word/a.xml'],
	['word/a.xml', 'Index/Document.iwa'],
	['Index/Document.iwa', 'word/a.xml', 'META-INF/MANIFEST.MF'],
]) {
	const entries = order.map(name => zipEntry({name, data: name === '[Content_Types].xml' ? contentTypes('nothing') : 'data'}));
	add('zip order', zipOf(...entries));
	add('zip order', bytes(...entries));
	add('zip order', bytes(...entries, endOfCentralDirectory));
	add('zip order', bytes(...entries, randomBytes(8)));
	add('zip order', bytes(...entries, u32(0xE0_11_CF_D0, false), randomBytes(8)));
}

// [Content_Types].xml that cannot be parsed (too big, method 9, bad deflate) before and
// after content directories, and what follows it.
const docxTypes = contentTypes('application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml');
for (const broken of [
	{name: '[Content_Types].xml', data: docxTypes, compressedSize: 0x10_00_01},
	{name: '[Content_Types].xml', data: docxTypes, uncompressedSize: 0x10_00_01},
	{name: '[Content_Types].xml', data: docxTypes, uncompressedSize: 0x10_00_00},
	{name: '[Content_Types].xml', data: docxTypes, method: 9},
	{name: '[Content_Types].xml', data: docxTypes, method: 12},
	{name: '[Content_Types].xml', data: docxTypes, method: 8, compressed: bytes([0xFF, 0xFF, 0xFF, 0xFF])},
	{name: '[Content_Types].xml', data: docxTypes, method: 8, compressed: deflateRawSync(docxTypes).subarray(0, 20)},
	{name: '[Content_Types].xml', data: docxTypes, flags: 1},
	{name: 'mimetype', data: 'application/epub+zip', compressedSize: 0x10_00_01},
	{name: 'mimetype', data: 'application/epub+zip', method: 9},
	{name: 'mimetype', data: 'application/epub+zip', method: 8, compressed: bytes([7])},
]) {
	add('zip broken', zipOf(zipEntry(broken)));
	add('zip broken', zipOf(zipEntry({name: 'word/document.xml', data: 'w'}), zipEntry(broken)));
	add('zip broken', zipOf(zipEntry({name: 'word/document.xml', data: 'w'}), zipEntry(broken), zipEntry({name: 'xl/x.xml', data: 'x'})));
	add('zip broken', zipOf(zipEntry(broken), zipEntry({name: 'ppt/x.xml', data: 'p'})));
	add('zip broken', zipOf(zipEntry(broken), zipEntry({name: '[Content_Types].xml', data: docxTypes})));
	add('zip broken', bytes(zipEntry({name: 'ppt/x.xml', data: 'p'}), zipEntry(broken)));
}

// Data descriptors: with/without signature, a wrong compressed-size field, stored and
// deflated text entries, skipped entries, and the 1 MiB scan budgets.
const ddText = 'application/vnd.oasis.opendocument.text';
for (const name of ['mimetype', '[Content_Types].xml', 'word/a.xml', 'other']) {
	const data = name === '[Content_Types].xml' ? docxTypes : ddText;
	for (const method of [0, 8]) {
		for (const variant of [{}, {descriptorSignature: false}, {descriptorSize: 1}, {descriptorSize: 0}]) {
			const entry = zipEntry({name, data, method, descriptor: true, ...variant});
			add('zip descriptor', zipOf(entry));
			add('zip descriptor', zipOf(entry, zipEntry({name: 'xl/x.xml', data: 'x'})));
			add('zip descriptor', zipOf(zipEntry({name: 'ppt/p.xml', data: 'p'}), entry));
			add('zip descriptor', bytes(entry));
			add('zip descriptor', bytes(entry, randomBytes(3)));
			for (let cut = entry.length - 20; cut < entry.length; cut++) {
				add('zip descriptor', entry.subarray(0, Math.max(cut, 0)));
			}
		}

		// The signature inside the data (with and without a matching size field).
		const inner = bytes(zipEncoder.encode(ddText), u32(0x08_07_4B_50, false), u32(0, false), u32(ddText.length + 4, false));
		add('zip descriptor', zipOf(zipEntry({name, data: inner, method: 0, descriptor: true})));
		add('zip descriptor', zipOf(zipEntry({name, data: bytes(u32(0x08_07_4B_50, false), [1, 2, 3, 4], u32(0, false)), method: 0, descriptor: true})));
	}
}

const big = n => {
	const data = new Uint8Array(n);
	for (let index = 0; index < n; index++) {
		data[index] = 0x61 + (index % 23);
	}

	return data;
};

for (const size of [0x10_00_00 - 64, 0x10_00_00 + 64, 0x18_00_00]) {
	for (const name of ['mimetype', 'word/a.xml', 'other']) {
		for (const method of [0, 8]) {
			add('zip big', zipOf(zipEntry({name, data: big(size), method, descriptor: true}), zipEntry({name: 'xl/x.xml', data: 'x'})));
			add('zip big', zipOf(zipEntry({name, data: big(size), method, descriptorSignature: false, descriptor: true})));
		}
	}
}

// Total descriptor scan over 1 MiB across entries, then a directory or a text entry.
add('zip big', zipOf(...Array.from({length: 3}, (_, index) => zipEntry({name: `ppt/s${index}.xml`, data: big(400_000), method: 0, descriptor: true})), zipEntry({name: 'mimetype', data: ddText})));
add('zip big', zipOf(...Array.from({length: 3}, (_, index) => zipEntry({name: `s${index}`, data: big(400_000), method: 0, descriptor: true})), zipEntry({name: 'mimetype', data: ddText})));
add('zip big', zipOf(...Array.from({length: 3}, (_, index) => zipEntry({name: `s${index}`, data: big(400_000), method: 0, descriptor: true})), zipEntry({name: 'word/x', data: 'x'})));
// Text entries at, over and under 1 MiB (header sizes true and lying), skipped big entries.
for (const size of [0x10_00_00, 0x10_00_01]) {
	add('zip big', zipOf(zipEntry({name: 'mimetype', data: bytes(zipEncoder.encode(ddText), new Uint8Array(size - ddText.length).fill(0x20)), method: 0})));
	add('zip big', zipOf(zipEntry({name: 'mimetype', data: bytes(zipEncoder.encode(ddText), new Uint8Array(size - ddText.length).fill(0x20)), method: 8})));
	add('zip big', zipOf(zipEntry({name: 'mimetype', data: bytes(zipEncoder.encode(ddText), new Uint8Array(size - ddText.length).fill(0x20)), method: 8, uncompressedSize: 10})));
	add('zip big', zipOf(zipEntry({name: '[Content_Types].xml', data: bytes(zipEncoder.encode(docxTypes), new Uint8Array(size - docxTypes.length).fill(0x20)), method: 8, uncompressedSize: 10}), zipEntry({name: 'word/x', data: 'x'})));
	add('zip big', zipOf(zipEntry({name: 'other.bin', data: big(size), method: 0}), zipEntry({name: 'mimetype', data: ddText})));
}

// 1024 entries is the limit (`maxEntryCount`, not a scan limit: no directory guess).
for (const count of [1023, 1024, 1025]) {
	const filler = Array.from({length: count - 1}, (_, index) => zipEntry({name: `f${index}`, data: '', method: 0}));
	for (const last of ['mimetype', 'word/a.xml', '[Content_Types].xml']) {
		const entry = zipEntry({name: last, data: last === 'mimetype' ? ddText : docxTypes});
		add('zip count', zipOf(...filler, entry));
		add('zip count', zipOf(zipEntry({name: 'word/w', data: ''}), ...filler, entry));
	}
}

// Every truncation of small archives (each header field), and flips of their headers.
const smallArchives = [
	zipOf(zipEntry({name: 'mimetype', data: 'application/epub+zip', method: 0}), zipEntry({name: 'META-INF/container.xml', data: '<c/>'})),
	zipOf(zipEntry({name: '[Content_Types].xml', data: docxTypes}), zipEntry({name: 'word/document.xml', data: '<w/>'})),
	zipOf(zipEntry({name: 'word/document.xml', data: '<w/>', extra: [1, 0, 4, 0, 1, 2, 3, 4]}), zipEntry({name: '[Content_Types].xml', data: docxTypes, descriptor: true})),
	zipOf(zipEntry({name: 'mimetype', data: 'application/vnd.oasis.opendocument.text', descriptor: true, method: 0}), zipEntry({name: 'content.xml', data: 'c'})),
	zipOf(zipEntry({name: 'Index/Document.iwa', data: 'd'}), zipEntry({name: 'Index/Tables/t', data: 't'})),
];
for (const archive of smallArchives) {
	withTruncations('zip truncation', archive);
	for (let index = 0; index < Math.min(archive.length, 120); index++) {
		for (const flip of [0xFF, 0x01, 0x08, 0x80]) {
			const flipped = Uint8Array.from(archive);
			flipped[index] ^= flip;
			add('zip flip', flipped);
		}
	}

	for (let n = 0; n < 200; n++) {
		const mutated = Uint8Array.from(archive);
		for (let k = 0; k < 3; k++) {
			mutated[Math.floor(random() * mutated.length)] = Math.floor(random() * 256);
		}

		add('zip mutation', mutated);
	}
}

// Behind a UTF-8 BOM / ID3 (the walk starts where re-entry left the tokenizer).
add('zip', bytes([0xEF, 0xBB, 0xBF], smallArchives[0]));
add('zip', bytes('ID3', [4, 0, 0], syncSafe(4), [0, 0, 0, 0], smallArchives[1]));
add('zip', bytes('PK', [3, 4]));
add('zip', bytes('PK', [3, 4], new Uint8Array(26)));
add('zip', bytes('PK', [3, 4], new Uint8Array(30)));
add('zip', bytes('PK', [5, 6], new Uint8Array(30)));
add('zip', bytes('PK', [7, 8], new Uint8Array(30)));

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

// ZIP-based documents, written like their producers do (central directory included).
const rels = '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>';
const ooxml = (main, dir, part) => realZip([
	{name: '[Content_Types].xml', data: contentTypes(main)},
	{name: '_rels/.rels', data: rels},
	{name: `${dir}/${part}`, data: '<x/>'},
	{name: 'docProps/app.xml', data: '<p/>'},
]);
add('real', ooxml('application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml', 'word', 'document.xml'));
add('real', ooxml('application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml', 'xl', 'workbook.xml'));
add('real', ooxml('application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml', 'ppt', 'presentation.xml'));
add('real', ooxml('application/vnd.ms-word.document.macroEnabled.main+xml', 'word', 'document.xml'));
add('real', ooxml('application/vnd.ms-excel.sheet.macroEnabled.main+xml', 'xl', 'workbook.xml'));
add('real', ooxml('application/vnd.ms-visio.drawing.main+xml', 'visio', 'document.xml'));
add('real', realZip([{name: '[Content_Types].xml', data: contentTypes('application/vnd.ms-package.3dmanufacturing-3dmodel+xml')}, {name: '3D/3dmodel.model', data: '<model/>'}]));
add('real', realZip([{name: '_rels/.rels', data: rels}, {name: 'word/document.xml', data: '<w/>'}, {name: '[Content_Types].xml', data: contentTypes('application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml')}]));
for (const mime of ['application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/epub+zip']) {
	add('real', realZip([{name: 'mimetype', data: mime, method: 0}, {name: 'META-INF/manifest.xml', data: '<manifest/>'}, {name: 'content.xml', data: '<c/>'}]));
}

add('real', realZip([{name: 'META-INF/MANIFEST.MF', data: 'Manifest-Version: 1.0\r\n\r\n'}, {name: 'com/example/Main.class', data: bytes([0xCA, 0xFE, 0xBA, 0xBE], randomBytes(40))}]));
add('real', realZip([{name: 'AndroidManifest.xml', data: randomBytes(64)}, {name: 'classes.dex', data: bytes('dex\n035\u0000', randomBytes(64))}, {name: 'resources.arsc', data: randomBytes(64)}]));
add('real', realZip([{name: 'manifest.json', data: '{}'}, {name: 'META-INF/mozilla.rsa', data: randomBytes(64)}]));
add('real', realZip([{name: 'Index/Document.iwa', data: randomBytes(32)}, {name: 'Index/MasterSlide-1.iwa', data: randomBytes(32)}]));
add('real', realZip([{name: 'Index/Document.iwa', data: randomBytes(32)}, {name: 'Index/Tables/DataList.iwa', data: randomBytes(32)}]));
add('real', realZip([{name: 'Index/Document.iwa', data: randomBytes(32)}, {name: 'Index/CalculationEngine.iwa', data: randomBytes(32)}]));
add('real', realZip([{name: 'readme.txt', data: 'hello'}, {name: 'data.bin', data: randomBytes(3000)}]));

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
