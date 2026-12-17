// e-invoice-eu's FormatFactoryService, with the library's format list as app code.
import { Injectable, NotFoundException } from '@nestjs/common';
import { ApiProperty } from '@nestjs/swagger';

import { AppConfigService } from '../app-config/app-config.service';

export class FormatInfo {
	@ApiProperty({ description: 'The name of the format', example: 'UBL' })
	name!: string;

	@ApiProperty({ description: 'The customization ID of the format', example: 'urn:cen.eu:en16931:2017' })
	customizationID!: string;

	@ApiProperty({ description: 'The appropriate MIME type of the format', example: 'application/xml' })
	mimeType!: string;

	@ApiProperty({ description: "The basic syntax of the format ('UBL' or 'CII')", example: 'UBL' })
	syntax!: 'UBL' | 'CII';
}

const FORMATS: FormatInfo[] = [
	{ name: 'UBL', customizationID: 'urn:cen.eu:en16931:2017', mimeType: 'application/xml', syntax: 'UBL' },
	{ name: 'CII', customizationID: 'urn:cen.eu:en16931:2017', mimeType: 'application/xml', syntax: 'CII' },
	{ name: 'Factur-X-EN16931', customizationID: 'urn:cen.eu:en16931:2017', mimeType: 'application/pdf', syntax: 'CII' },
];

@Injectable()
export class FormatFactoryService {
	constructor(private readonly appConfigService: AppConfigService) {}

	listFormatServices(): FormatInfo[] {
		return FORMATS;
	}

	createFormatService(format: string): FormatInfo {
		const normalized = this.normalizeFormat(format);
		const found = FORMATS.find((info) => info.name.toLowerCase() === normalized);
		if (!found) {
			throw new NotFoundException(`Format '${format}' not supported.`);
		}
		return found;
	}

	normalizeFormat(format: string): string {
		return format.toLowerCase();
	}
}
