// e-invoice-eu's AppModule, with its `validate` (valibot) replaced by a configuration
// factory over the same `AppConfigService.loadConfig(env)` (of the variables it reads).
import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { APP_INTERCEPTOR } from '@nestjs/core';

import { AppConfigModule } from './app-config/app-config.module';
import { AppConfigService } from './app-config/app-config.service';
import { FormatFactoryService } from './format/format.factory.service';
import { FormatModule } from './format/format.module';
import { InvoiceModule } from './invoice/invoice.module';
import { MappingModule } from './mapping/mapping.module';
import { MappingService } from './mapping/mapping.service';
import { SchemaModule } from './schema/schema.module';
import { LoggingInterceptor } from './utils/logging.interceptor';

@Module({
	imports: [
		ConfigModule.forRoot({
			isGlobal: true,
			load: [
				() =>
					AppConfigService.loadConfig({
						PORT: process.env.PORT,
						LIBRE_OFFICE: process.env.LIBRE_OFFICE,
						LIBREOFFICE: process.env.LIBREOFFICE,
						MAX_ATTACHMENTS: process.env.MAX_ATTACHMENTS,
						MAX_SIZE_MB: process.env.MAX_SIZE_MB,
					}),
			],
		}),
		FormatModule,
		InvoiceModule,
		MappingModule,
		SchemaModule,
		AppConfigModule,
	],
	providers: [
		MappingService,
		FormatFactoryService,
		{
			provide: APP_INTERCEPTOR,
			useClass: LoggingInterceptor,
		},
	],
})
export class AppModule {}
