// e-invoice-eu's InvoiceController (its `create` route as it is, the library's
// ValidationError replaced, the error it logs without V8's stack).
import {
	BadRequestException,
	Body,
	Controller,
	HttpStatus,
	InternalServerErrorException,
	Logger,
	Param,
	Post,
	Res,
	UploadedFiles,
	UseInterceptors,
} from '@nestjs/common';
import { FileFieldsInterceptor } from '@nestjs/platform-express';
import { ApiConsumes, ApiParam, ApiTags } from '@nestjs/swagger';
import type { Response } from 'express';

import type { Invoice } from '../mapping/mapping.service';
import { MappingService } from '../mapping/mapping.service';
import type { InvoiceAttachment } from './invoice.service';
import { InvoiceService } from './invoice.service';

@ApiTags('invoice')
@Controller('invoice')
export class InvoiceController {
	constructor(
		private readonly invoiceService: InvoiceService,
		private readonly mappingService: MappingService,
		private readonly logger: Logger,
	) {}

	@Post('create/:format')
	@ApiParam({ name: 'format', type: String, example: 'UBL' })
	@ApiConsumes('multipart/form-data')
	@UseInterceptors(
		FileFieldsInterceptor([
			{ name: 'invoice', maxCount: 1 },
			{ name: 'mapping', maxCount: 1 },
			{ name: 'spreadsheet', maxCount: 1 },
			{ name: 'pdf', maxCount: 1 },
			{ name: 'attachment' }, // FIXME! How to set maxCount asynchronously?
		]),
	)
	async create(
		@Res() response: Response,
		@Param('format') format: string,
		@UploadedFiles()
		files: {
			spreadsheet?: Express.Multer.File[];
			invoice?: Express.Multer.File[];
			mapping?: Express.Multer.File[];
			pdf?: Express.Multer.File[];
			attachment?: Express.Multer.File[];
		},

		@Body()
		body: {
			lang?: string;
			attachmentID?: string[];
			attachmentDescription?: string[];
			embedPDF?: boolean;
			pdfID?: string;
			pdfDescription?: string;
		},
	) {
		const { mapping, invoice, pdf, attachment } = files;
		const spreadsheet = files.spreadsheet;

		let attachmentIDs = body.attachmentID || [];
		if (typeof attachmentIDs !== 'object') attachmentIDs = [attachmentIDs];

		let attachmentDescriptions = body.attachmentDescription || [];
		if (typeof attachmentDescriptions !== 'object')
			attachmentDescriptions = [attachmentDescriptions];

		if (!invoice && !mapping) {
			throw new BadRequestException(
				'Either an invoice or mapping file must be provided',
			);
		} else if (invoice && mapping) {
			throw new BadRequestException(
				'Both an invoice and mapping file cannot be provided',
			);
		} else if (mapping && !spreadsheet) {
			throw new BadRequestException('No invoice file uploaded');
		}

		const attachments: InvoiceAttachment[] = [];
		if (attachment) {
			for (let i = 0; i < attachment.length; ++i) {
				attachments[i] = {
					file: attachment[i],
					id: attachmentIDs[i],
					description: attachmentDescriptions[i],
				};
			}
		}

		try {
			let invoiceData: Invoice;
			if (invoice) {
				invoiceData = JSON.parse(
					invoice[0].buffer.toString(),
				) as unknown as Invoice;
			} else {
				invoiceData = this.mappingService.transform(
					format.toLowerCase(),
					mapping![0].buffer.toString(),
					spreadsheet![0].buffer,
				);
			}

			const document = await this.invoiceService.generate(invoiceData, {
				format: format.toLowerCase(),
				spreadsheet: spreadsheet ? spreadsheet[0] : undefined,
				pdf: pdf ? pdf[0] : undefined,
				lang: body.lang ?? 'en',
				attachments: attachments,
				embedPDF: body.embedPDF,
				pdfID: body.pdfID,
				pdfDescription: body.pdfDescription,
			});
			if (typeof document === 'string') {
				response.set('Content-Type', 'application/xml');
			} else {
				response.set('Content-Type', 'application/pdf');
			}
			response.status(HttpStatus.CREATED).send(document);
		} catch (error) {
			if (error instanceof RangeError) {
				throw new BadRequestException({
					message: 'Transformation failed.',
					details: error.message,
				});
			} else {
				if (error instanceof Error) {
					this.logger.error(`unknown error: ${error.message}`);
				} else {
					this.logger.error('unknown error: ', error);
				}
				throw new InternalServerErrorException();
			}
		}
	}
}
