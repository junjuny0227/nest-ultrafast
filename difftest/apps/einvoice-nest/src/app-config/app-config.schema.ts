// The type valibot infers from e-invoice-eu's schema, written out.
export type AppConfig = {
	server: { port: number };
	programs: { libreOffice: string };
	uploads: { maxAttachments: number; maxSizeMb: number };
};
