// e-invoice-eu's InvoiceService, with the library's generator as app code: XML text,
// or the bytes of a `Buffer` for Factur-X.
import { Injectable, Logger } from '@nestjs/common';

import { AppConfigService } from '../app-config/app-config.service';
import { FormatFactoryService } from '../format/format.factory.service';
import { Invoice } from '../mapping/mapping.service';

export type InvoiceAttachment = {
	file: Express.Multer.File;
	id?: string;
	description?: string;
};

type InvoiceServiceOptions = {
	format: string;
	spreadsheet?: Express.Multer.File;
	pdf?: Express.Multer.File;
	lang: string;
	attachments: InvoiceAttachment[];
	embedPDF?: boolean;
	pdfID?: string;
	pdfDescription?: string;
};

@Injectable()
export class InvoiceService {
	private readonly logger = new Logger(InvoiceService.name);

	constructor(
		private readonly appConfigService: AppConfigService,
		private readonly formatFactoryService: FormatFactoryService,
	) {}

	async generate(
		input: Invoice,
		options: InvoiceServiceOptions,
	): Promise<string | Uint8Array> {
		const info = this.formatFactoryService.createFormatService(options.format);
		const libreOffice = this.appConfigService.get('programs').libreOffice;
		const attachments = options.attachments.map(
			(attachment, i) =>
				`<attachment n="${i}" id="${attachment.id ?? ''}" name="${attachment.file.originalname}" type="${attachment.file.mimetype}" size="${attachment.file.size}">${attachment.description ?? ''}</attachment>`,
		);
		this.logger.log(`generating ${info.name} (${options.lang}) with ${attachments.length} attachments`);
		const xml = `<invoice syntax="${info.syntax}" lang="${options.lang}" embed="${options.embedPDF ?? ''}" office="${libreOffice}">${JSON.stringify(input)}${attachments.join('')}</invoice>`;
		if (info.mimeType === 'application/pdf') {
			return Buffer.from(`%PDF-1.7\n${xml}\n%%EOF`);
		}
		return xml;
	}
}
