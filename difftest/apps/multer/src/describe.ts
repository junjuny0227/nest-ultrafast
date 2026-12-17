/** What a test reads of an uploaded file: every property multer sets, the bytes as text. */
export function describe(file: Express.Multer.File | undefined) {
  if (!file) return { missing: true, value: String(file) };
  return {
    keys: Object.keys(file),
    fieldname: file.fieldname,
    originalname: file.originalname,
    encoding: file.encoding,
    mimetype: file.mimetype,
    size: file.size,
    length: file.buffer.length,
    text: file.buffer.toString(),
    base64: file.buffer.toString('base64'),
  };
}
