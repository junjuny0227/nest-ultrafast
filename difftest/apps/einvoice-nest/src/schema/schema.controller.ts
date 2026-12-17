// e-invoice-eu's SchemaController, with the library's JSON schemas as app constants.
import { Controller, Get } from '@nestjs/common';
import { ApiOkResponse, ApiTags } from '@nestjs/swagger';

const mappingSchema = {
	$schema: 'https://json-schema.org/draft/2019-09/schema',
	type: 'object',
	properties: { meta: { type: 'object' }, ubl: { type: 'object' } },
	required: ['meta', 'ubl'],
};

const invoiceSchema = {
	$schema: 'https://json-schema.org/draft/2019-09/schema',
	type: 'object',
	properties: { 'ubl:Invoice': { type: 'object' } },
};

@ApiTags('schema')
@Controller('schema')
export class SchemaController {
	@Get('mapping')
	@ApiOkResponse({ description: 'The JSON Schema for mappings' })
	mapping(): object {
		return mappingSchema;
	}

	@Get('invoice')
	@ApiOkResponse({ description: 'The JSON Schema for invoice data' })
	invoice(): object {
		return invoiceSchema;
	}
}
