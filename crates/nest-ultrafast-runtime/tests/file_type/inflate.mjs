// The oracle of `tests/file_type_inflate.rs`: seeded raw-deflate streams (valid ones
// from zlib at every level and strategy, hand-made edge streams, and >= 100,000
// mutations of them: bit flips, byte overwrites, truncations, splices, inserted and
// deleted bytes, appended junk, random bytes; dynamic blocks built field by field around
// the code-table rules), each run through
// @tokenizer/inflate 0.6.1's `ZipHandler.decompressDeflateRaw` (Node's
// `DecompressionStream('deflate-raw')`, `maxUncompressedSize` 1 MiB, trailing junk
// accepted), as file-type's ZIP detector runs it. Writes `[u32 LE length][stream]
// [u8 outcome][u32 output length][u32 fnv1a][u32 x31]` records (outcome 0 = bytes,
// 1 = ZipLimitError, 2 = TypeError 'Failed to deflate ZIP entry: ...') to argv[2] and
// prints the counts as JSON.
import {writeFileSync} from 'node:fs';
import {constants, deflateRawSync} from 'node:zlib';
import {fileURLToPath, pathToFileURL} from 'node:url';
import path from 'node:path';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../..');
const {ZipHandler, ZipLimitError} = await import(pathToFileURL(path.join(root, 'node_modules/@tokenizer/inflate/lib/index.js')));
const handler = new ZipHandler(undefined, {maxUncompressedSize: 1024 * 1024, maxCompressedSize: 1024 * 1024});

let seed = 0xDEF1_A7E5;
function random() {
	seed = (seed + 0x6D_2B_79_F5) | 0;
	let t = seed;
	t = Math.imul(t ^ (t >>> 15), t | 1);
	t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
	return ((t ^ (t >>> 14)) >>> 0) / 4_294_967_296;
}

const int = n => Math.floor(random() * n);
const randomBytes = n => Uint8Array.from({length: n}, () => int(256));

// Payloads: text, repetitive, random, long-distance matches, empty, about 1 MiB out.
const text = Buffer.from('<?xml version="1.0"?><Types><Override ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>application/epub+zip '.repeat(40));
const payloads = [
	Buffer.alloc(0),
	Buffer.from('a'),
	Buffer.from('application/epub+zip'),
	text.subarray(0, 300),
	text,
	Buffer.alloc(5000, 0x61),
	randomBytes(200),
	randomBytes(3000),
	Buffer.concat([randomBytes(40_000), randomBytes(1000)]),
	(() => {
		const block = randomBytes(2000);
		return Buffer.concat([block, randomBytes(31_000), block, randomBytes(2000), block]);
	})(),
	Uint8Array.from({length: 20_000}, (_, index) => (index * index) & 0x0F),
];
const seeds = [];
for (const payload of payloads) {
	for (const level of [0, 1, 6, 9]) {
		for (const strategy of [constants.Z_DEFAULT_STRATEGY, constants.Z_FILTERED, constants.Z_HUFFMAN_ONLY, constants.Z_RLE, constants.Z_FIXED]) {
			seeds.push(deflateRawSync(payload, {level, strategy}));
		}
	}

	// Several blocks (sync flushes, stored and compressed), and a small window.
	seeds.push(Buffer.concat([deflateRawSync(payload.subarray(0, payload.length >> 1), {finishFlush: constants.Z_SYNC_FLUSH}), deflateRawSync(payload.subarray(payload.length >> 1))]));
	seeds.push(deflateRawSync(payload, {windowBits: 9, memLevel: 1}));
}

const big = deflateRawSync(Buffer.alloc(1024 * 1024 + 1, 0x62));
const exact = deflateRawSync(Buffer.alloc(1024 * 1024, 0x62));
const bigText = deflateRawSync(Buffer.from(text.toString().repeat(200)));
// Hand-made streams: empty final fixed/stored blocks, non-final then nothing, block type 3,
// stored lengths (NLEN), fixed codes 286/287 and distances 30/31, a distance too far.
const edge = [
	[0x03, 0x00], [0x01, 0x00, 0x00, 0xFF, 0xFF], [0x01, 0x00, 0x00, 0xFF, 0xFE], [0x00, 0x00, 0x00, 0xFF, 0xFF], [0x07], [0x06], [0x02], [0x03],
	[0x01, 0x01, 0x00, 0xFE, 0xFF, 0x41], [0x01, 0x01, 0x00, 0xFE, 0xFF], [0x63, 0x18, 0x05], [0x63, 0x00, 0x02], [0x4B, 0x04, 0x02, 0x00],
	[0x73, 0x04, 0x02, 0x00], [0x63, 0x60, 0x00, 0x00], [0xFB, 0x0F, 0x00], [0x63, 0xF8, 0x0F, 0x00], [0x4B, 0x4C, 0x04, 0x01, 0x00],
	[0x05, 0xC0, 0x81, 0x00, 0x00, 0x00, 0x00, 0x00, 0x90, 0xFF, 0x6B, 0x04], [0x05, 0xE0, 0x81, 0x00, 0x00], [0x0D, 0xC0, 0x01], [0xED, 0xC0, 0x01, 0x01],
	[0x05, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
].map(stream => Uint8Array.from(stream));
seeds.push(...edge);

const streams = [];
const groupOf = [];
function add(group, stream) {
	streams.push(stream instanceof Uint8Array ? stream : Uint8Array.from(stream));
	groupOf.push(group);
}

for (const stream of [...seeds, big, exact, bigText]) {
	add('seed', stream);
	add('junk', Buffer.concat([stream, randomBytes(1 + int(20))]));
	add('junk', Buffer.concat([stream, Buffer.from([0x50, 0x4B, 0x07, 0x08]), randomBytes(12)]));
}

// Every single-bit flip of the small seeds (their headers are the dynamic code tables).
for (const stream of seeds.filter(stream => stream.length <= 200)) {
	for (let bit = 0; bit < stream.length * 8; bit++) {
		const flipped = Uint8Array.from(stream);
		flipped[bit >> 3] ^= 1 << (bit & 7);
		add('flip every bit', flipped);
	}
}

for (const stream of [big, exact, bigText]) {
	for (let n = 0; n < 40; n++) {
		const flipped = Uint8Array.from(stream);
		flipped[int(flipped.length)] ^= 1 << int(8);
		add('flip big', flipped);
		add('truncate big', stream.subarray(0, int(stream.length)));
	}
}

// Dynamic blocks built field by field, so the code tables sit on the accept/reject
// boundary: complete, incomplete and over-subscribed code sets (code-length, literal/
// length and distance), single codes of length 1 and longer, all-zero distance codes, a
// missing end-of-block code, HLIT > 286, HDIST > 30, repeats at the start or past the
// end, too short HCLEN, symbols 286/287 and distances 30/31, distances too far back.
class BitWriter {
	constructor() {
		this.out = [];
		this.bits = 0;
		this.count = 0;
	}

	write(value, length) {
		for (let index = 0; index < length; index++) {
			this.bits |= ((value >>> index) & 1) << this.count;
			if (++this.count === 8) {
				this.out.push(this.bits);
				this.bits = 0;
				this.count = 0;
			}
		}
	}

	code(code, length) {
		// Huffman codes go most significant bit first.
		for (let index = length - 1; index >= 0; index--) {
			this.write((code >>> index) & 1, 1);
		}
	}

	bytes() {
		return Uint8Array.from(this.count > 0 ? [...this.out, this.bits] : this.out);
	}
}

function canonical(lengths) {
	const count = new Array(16).fill(0);
	for (const length of lengths) {
		count[length]++;
	}

	count[0] = 0;
	const next = new Array(16).fill(0);
	let code = 0;
	for (let bits = 1; bits < 16; bits++) {
		code = (code + count[bits - 1]) << 1;
		next[bits] = code;
	}

	return lengths.map(length => length === 0 ? -1 : next[length]++);
}

// Lengths of a complete prefix code with `n` leaves (n >= 2), none longer than `max`.
function completeLengths(n, max) {
	const leaves = [1, 1];
	while (leaves.length < n) {
		const candidates = leaves.map((length, index) => [length, index]).filter(([length]) => length < max);
		if (candidates.length === 0) {
			break;
		}

		const [length, index] = candidates[int(candidates.length)];
		leaves.splice(index, 1, length + 1, length + 1);
	}

	return leaves;
}

function shuffled(values) {
	const out = [...values];
	for (let index = out.length - 1; index > 0; index--) {
		const other = int(index + 1);
		[out[index], out[other]] = [out[other], out[index]];
	}

	return out;
}

// A code over `size` symbols: complete over a random subset (which must hold `needed`),
// then maybe broken.
function tableLengths(size, needed, max) {
	const lengths = new Array(size).fill(0);
	const shape = int(10);
	if (shape === 0) {
		return lengths; // All zero.
	}

	if (shape === 1) {
		lengths[needed ?? int(size)] = random() < 0.6 ? 1 : 2 + int(max - 1); // One code.
		return lengths;
	}

	const leaves = completeLengths(2 + int(Math.min(size - 1, random() < 0.5 ? 6 : size)), max);
	const others = shuffled([...Array(size).keys()].filter(symbol => symbol !== needed));
	const symbols = needed === undefined || random() < 0.1 ? others : [needed, ...others];
	for (const [index, length] of leaves.entries()) {
		if (index < symbols.length) {
			lengths[symbols[index]] = length;
		}
	}

	if (shape === 2) {
		lengths[lengths.findIndex(length => length > 0)] = 0; // Incomplete.
	} else if (shape === 3) {
		const free = lengths.findIndex(length => length === 0);
		if (free >= 0) {
			lengths[free] = Math.max(...lengths); // Over-subscribed.
		}
	} else if (shape === 4) {
		const used = lengths.findIndex(length => length > 0);
		lengths[used] = Math.min(max, lengths[used] + 1); // Incomplete (or still complete).
	}

	return lengths;
}

const LENGTH_EXTRA = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0, 0, 0];
const DISTANCE_EXTRA = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 0, 0];
const CODE_LENGTH_ORDER = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

function dynamicBlock(w, final) {
	const hlit = random() < 0.9 ? int(30) : 30 + int(2); // 257 + hlit symbols (> 286 refused)
	const hdist = random() < 0.9 ? int(30) : 30 + int(2); // 1 + hdist symbols (> 30 refused)
	const literalLengths = tableLengths(257 + hlit, random() < 0.95 ? 256 : undefined, 15);
	const distanceLengths = tableLengths(1 + hdist, undefined, 15);

	// The code-length symbols for both tables, with repeats now and then.
	const all = [...literalLengths, ...distanceLengths];
	const sequence = [];
	for (let index = 0; index < all.length;) {
		const length = all[index];
		let run = 1;
		while (index + run < all.length && all[index + run] === length) {
			run++;
		}

		if (length === 0 && run >= 3 && random() < 0.8) {
			const take = Math.min(run, 138);
			sequence.push(take <= 10 ? [17, 3, take - 3] : [18, 7, take - 11]);
			index += take;
		} else if (index > 0 && run >= 3 && all[index - 1] === length && random() < 0.8) {
			const take = Math.min(run, 6);
			sequence.push([16, 2, take - 3]);
			index += take;
		} else {
			sequence.push([length, 0, 0]);
			index++;
		}
	}

	const breakage = int(12);
	if (breakage === 0) {
		sequence.unshift([16, 2, int(4)]); // Repeat with no previous length.
	} else if (breakage === 1) {
		sequence.push([18, 7, int(128)]); // Past the end.
	} else if (breakage === 2 && sequence.length > 1) {
		sequence.pop(); // Short.
	}

	const used = [...new Set(sequence.map(([symbol]) => symbol))];
	let clLengths = new Array(19).fill(0);
	if (used.length === 1) {
		clLengths[used[0]] = 1 + int(2);
	} else {
		const leaves = completeLengths(used.length, 7);
		const order = shuffled(used);
		for (const [index, length] of leaves.entries()) {
			if (index < order.length) {
				clLengths[order[index]] = length;
			}
		}
	}

	if (breakage === 3) {
		const at = clLengths.findIndex(length => length > 0);
		clLengths[at] = Math.min(7, clLengths[at] + 1); // Incomplete code-length code.
	} else if (breakage === 4) {
		const free = clLengths.findIndex(length => length === 0);
		if (free >= 0) {
			clLengths[free] = 1; // Over-subscribed code-length code.
		}
	}

	let hclen = Math.max(4, ...CODE_LENGTH_ORDER.map((symbol, index) => clLengths[symbol] > 0 ? index + 1 : 0));
	if (breakage === 5) {
		hclen = Math.max(4, hclen - 1 - int(3)); // Drops a used length.
	}

	w.write(final ? 1 : 0, 1);
	w.write(2, 2);
	w.write(hlit, 5);
	w.write(hdist, 5);
	w.write(hclen - 4, 4);
	for (let index = 0; index < hclen; index++) {
		w.write(clLengths[CODE_LENGTH_ORDER[index]], 3);
	}

	const clCodes = canonical(clLengths);
	for (const [symbol, extraLength, extra] of sequence) {
		if (clCodes[symbol] < 0) {
			w.write(int(128), 7);
			continue;
		}

		w.code(clCodes[symbol], clLengths[symbol]);
		w.write(extra, extraLength);
	}

	// Data: literals, matches (some too far back, some with symbols 286/287 or distance
	// codes 30/31), then end-of-block.
	const literalCodes = canonical(literalLengths);
	const distanceCodes = canonical(distanceLengths);
	const present = (codes, symbols) => symbols.filter(symbol => codes[symbol] >= 0);
	const literals = present(literalCodes, [...Array(256).keys()]);
	const matches = present(literalCodes, [...Array(literalLengths.length - 257).keys()].map(index => 257 + index));
	const distances = present(distanceCodes, [...Array(distanceLengths.length).keys()]);
	let produced = 0;
	for (let n = int(40); n > 0; n--) {
		if (matches.length > 0 && distances.length > 0 && produced > 0 && random() < 0.4) {
			const symbol = matches[int(matches.length)];
			w.code(literalCodes[symbol], literalLengths[symbol]);
			w.write(int(1 << (LENGTH_EXTRA[symbol - 257] ?? 0)), LENGTH_EXTRA[symbol - 257] ?? 0);
			const distance = distances[int(distances.length)];
			w.code(distanceCodes[distance], distanceLengths[distance]);
			w.write(int(1 << DISTANCE_EXTRA[distance]), DISTANCE_EXTRA[distance]);
			produced += 3;
		} else if (literals.length > 0) {
			const symbol = literals[int(literals.length)];
			w.code(literalCodes[symbol], literalLengths[symbol]);
			produced++;
		}
	}

	if (literalCodes[256] >= 0 && random() < 0.95) {
		w.code(literalCodes[256], literalLengths[256]);
	}
}

for (let n = 0; n < 30_000; n++) {
	const w = new BitWriter();
	if (random() < 0.15) {
		// A stored or fixed block first.
		w.write(0, 1);
		w.write(1, 2);
		w.code(0x30 + 0x41, 8);
		w.code(0, 7);
	}

	dynamicBlock(w, random() < 0.9);
	if (random() < 0.2) {
		dynamicBlock(w, true);
	}

	const stream = w.bytes();
	add('dynamic tables', random() < 0.2 ? Buffer.concat([stream, randomBytes(int(6))]) : stream);
}

// Header bits weigh most: bias positions toward the start.
const position = length => random() < 0.6 ? int(Math.min(length, 48)) : int(length);
const pick = () => seeds[int(seeds.length)];
while (streams.length < 150_000) {
	const kind = int(7);
	const stream = pick();
	if (stream.length === 0) {
		continue;
	}

	switch (kind) {
		case 0: {
			const mutated = Uint8Array.from(stream);
			for (let k = 1 + int(4); k > 0; k--) {
				mutated[position(mutated.length)] ^= 1 << int(8);
			}

			add('bit flips', mutated);
			break;
		}

		case 1: {
			const mutated = Uint8Array.from(stream);
			for (let k = 1 + int(3); k > 0; k--) {
				mutated[position(mutated.length)] = int(256);
			}

			add('byte overwrite', mutated);
			break;
		}

		case 2: {
			add('truncation', stream.subarray(0, int(stream.length + 1)));
			break;
		}

		case 3: {
			const other = pick();
			add('splice', Buffer.concat([stream.subarray(0, int(stream.length + 1)), other.subarray(int(other.length + 1))]));
			break;
		}

		case 4: {
			const at = position(stream.length);
			add('insert/delete', random() < 0.5
				? Buffer.concat([stream.subarray(0, at), randomBytes(1 + int(3)), stream.subarray(at)])
				: Buffer.concat([stream.subarray(0, at), stream.subarray(at + 1 + int(3))]));
			break;
		}

		case 5: {
			const mutated = Buffer.concat([stream, randomBytes(int(8))]);
			mutated[position(mutated.length)] ^= 1 << int(8);
			add('flip + junk', mutated);
			break;
		}

		default: {
			add('random bytes', randomBytes(1 + int(80)));
		}
	}
}

function hashes(data) {
	let fnv = 0x81_1C_9D_C5;
	let x31 = 0;
	for (const byte of data) {
		fnv = Math.imul(fnv ^ byte, 0x01_00_01_93);
		x31 = (Math.imul(x31, 31) + byte) | 0;
	}

	return [fnv >>> 0, x31 >>> 0];
}

const records = [];
const outcomes = {bytes: 0, limit: 0, failed: 0};
const groups = {};
for (const [index, stream] of streams.entries()) {
	let outcome = 0;
	let output = new Uint8Array(0);
	try {
		output = await handler.decompressDeflateRaw(stream);
	} catch (error) {
		if (error instanceof ZipLimitError && error.limit === 'maxUncompressedSize') {
			outcome = 1;
		} else if (error instanceof TypeError && error.message.startsWith('Failed to deflate ZIP entry:')) {
			outcome = 2;
		} else {
			throw error;
		}
	}

	const name = ['bytes', 'limit', 'failed'][outcome];
	outcomes[name]++;
	groups[groupOf[index]] ??= {bytes: 0, limit: 0, failed: 0};
	groups[groupOf[index]][name]++;
	const head = Buffer.alloc(4);
	head.writeUInt32LE(stream.length);
	const tail = Buffer.alloc(13);
	tail[0] = outcome;
	tail.writeUInt32LE(output.length, 1);
	const [fnv, x31] = hashes(output);
	tail.writeUInt32LE(fnv, 5);
	tail.writeUInt32LE(x31, 9);
	records.push(head, stream, tail);
}

writeFileSync(process.argv[2], Buffer.concat(records));
console.log(JSON.stringify({node: process.version, streams: streams.length, seeds: seeds.length, outcomes, groups}));
