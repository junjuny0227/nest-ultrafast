// e-invoice-eu's MappingService, with the library's transformation as app code: a
// mapping of `key: value` lines applied to the spreadsheet's text.
import { Injectable, Logger } from '@nestjs/common';

export type Field = { key: string; value: string };
export type Invoice = { format: string; fields: Field[]; size: number };

@Injectable()
export class MappingService {
	private readonly logger = new Logger(MappingService.name);

	transform(format: string, mapping: string, dataBuffer: Buffer): Invoice {
		const fields: Field[] = [];
		let count = 0;
		for (const line of mapping.split('\n')) {
			const at = line.indexOf(':');
			if (at < 0) continue;
			fields[count] = { key: line.slice(0, at).trim(), value: line.slice(at + 1).trim() };
			count += 1;
		}
		if (fields.length === 0) {
			// Stands for the library's (ajv's) `ValidationError`.
			throw new RangeError('the mapping has no fields');
		}
		if (format === 'boom') {
			throw new Error(`cannot transform ${dataBuffer.length} bytes`);
		}
		this.logger.log(`mapped ${fields.length} fields to ${format}`);
		return { format, fields, size: dataBuffer.length };
	}
}
