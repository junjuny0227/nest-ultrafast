// e-invoice-eu's MappingController (`RangeError` stands for ajv's `ValidationError`); the
// error it logs leaves out V8's stack.
import {
	BadRequestException,
	Controller,
	InternalServerErrorException,
	Logger,
	Param,
	Post,
	UploadedFiles,
	UseInterceptors,
} from '@nestjs/common';
import { FileFieldsInterceptor } from '@nestjs/platform-express';
import { ApiConsumes, ApiTags } from '@nestjs/swagger';

import type { Invoice } from './mapping.service';
import { MappingService } from './mapping.service';

@ApiTags('mapping')
@Controller('mapping')
export class MappingController {
	constructor(
		private readonly mappingService: MappingService,
		private readonly logger: Logger,
	) {}

	@Post('transform/:format')
	@ApiConsumes('multipart/form-data')
	@UseInterceptors(
		FileFieldsInterceptor([
			{ name: 'spreadsheet', maxCount: 1 },
			{ name: 'mapping', maxCount: 1 },
		]),
	)
	transform(
		@Param('format') format: string,
		@UploadedFiles()
		files: {
			spreadsheet?: Express.Multer.File[];
			mapping?: Express.Multer.File[];
		},
	): Invoice {
		const dataFile = files.spreadsheet;
		if (!dataFile) {
			throw new BadRequestException('No invoice file uploaded');
		}

		const mappingFile = files.mapping?.[0];
		if (!mappingFile) {
			throw new BadRequestException('No mapping file uploaded');
		}

		try {
			return this.mappingService.transform(
				format,
				mappingFile.buffer.toString(),
				dataFile[0].buffer,
			);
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
