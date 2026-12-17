//! strtok3 10.8.0's `BufferTokenizer` (`lib/BufferTokenizer.js`, `lib/AbstractTokenizer.js`)
//! over the uploaded bytes, the `TokenizerView` that the EBML reader borrows
//! (`lib/TokenizerView.js`), and file-type's `parser.js` (`getSafeBound`, `safeIgnore`,
//! `checkBytes`). strtok3: MIT License, Copyright (c) 2026 Borewit; file-type: MIT
//! License, Copyright (c) Sindre Sorhus (the full notice is in `file_type/mod.rs`).

/// The errors the port tells apart, by the `instanceof` checks file-type makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Error {
    /// strtok3's `EndOfStreamError`.
    EndOfStream,
    /// file-type's `ParserHardLimitError` (`getSafeBound`).
    HardLimit,
    /// strtok3's `TokenizerBoundaryError` (a read past a view's end).
    Boundary,
    /// Any other throw (one no `instanceof` test of file-type catches): it leaves
    /// `fileTypeFromBuffer`, and Nest reads it as "not detected".
    Thrown,
}

/// `strtok3.fromBuffer(buffer)`: `fileInfo.size` is the buffer's length.
pub(super) struct Tokenizer<'a> {
    data: &'a [u8],
    /// `tokenizer.position`; it can pass the end (`readBuffer` with `mayBeLess`).
    pub(super) position: u64,
}

impl<'a> Tokenizer<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Tokenizer { data, position: 0 }
    }

    /// `tokenizer.fileInfo.size`.
    pub(super) fn size(&self) -> u64 {
        self.data.len() as u64
    }

    /// `peekBuffer(target, {length, position, mayBeLess})`: copies the bytes that
    /// exist to the START of `target` and leaves the rest of it as it was.
    pub(super) fn peek_buffer(
        &self,
        target: &mut [u8],
        length: usize,
        position: Option<u64>,
        may_be_less: bool,
    ) -> Result<usize, Error> {
        let position = position.unwrap_or(self.position);
        let available = self.size().saturating_sub(position);
        let bytes2read = (length as u64).min(available) as usize;
        if !may_be_less && bytes2read < length {
            return Err(Error::EndOfStream);
        }
        let start = position.min(self.size()) as usize;
        target[..bytes2read].copy_from_slice(&self.data[start..start + bytes2read]);
        Ok(bytes2read)
    }

    /// `readBuffer(target, {length, position, mayBeLess})`.
    pub(super) fn read_buffer(
        &mut self,
        target: &mut [u8],
        length: usize,
        position: Option<u64>,
        may_be_less: bool,
    ) -> Result<usize, Error> {
        let position = position.unwrap_or(self.position);
        let bytes_read = self.peek_buffer(target, length, Some(position), may_be_less)?;
        self.position = position + bytes_read as u64;
        Ok(bytes_read)
    }

    /// `readToken(token)` for a token of `len` bytes, returning its bytes.
    pub(super) fn read_token(&mut self, len: usize) -> Result<Vec<u8>, Error> {
        self.read_token_at(len, self.position)
    }

    /// `readToken(token, position)`: `validateTokenRead` refuses a token past the end.
    pub(super) fn read_token_at(&mut self, len: usize, position: u64) -> Result<Vec<u8>, Error> {
        if len as i128 > self.size() as i128 - position as i128 {
            return Err(Error::EndOfStream);
        }
        let mut bytes = vec![0; len];
        let read = self.read_buffer(&mut bytes, len, Some(position), false)?;
        if read < len {
            return Err(Error::EndOfStream);
        }
        Ok(bytes)
    }

    /// `peekNumber(Token.UINT8)`.
    pub(super) fn peek_u8(&self) -> Result<u8, Error> {
        let mut byte = [0u8; 1];
        self.peek_buffer(&mut byte, 1, None, false)?;
        Ok(byte[0])
    }

    /// `ignore(length)`: with a known size it stops at the end instead of failing.
    pub(super) fn ignore(&mut self, length: u64) -> u64 {
        let bytes_left = self.size().saturating_sub(self.position);
        if length > bytes_left {
            self.position += bytes_left;
            return bytes_left;
        }
        self.position += length;
        length
    }
}

/// `getSafeBound(value, maximum)`: a value outside `0..=maximum` is a `ParserHardLimitError`.
pub(super) fn safe_bound(value: f64, maximum: f64) -> Result<u64, Error> {
    if !value.is_finite() || value < 0.0 || value > maximum {
        return Err(Error::HardLimit);
    }
    Ok(value as u64)
}

/// `safeIgnore(tokenizer, length, {maximumLength})`.
pub(super) fn safe_ignore(
    t: &mut Tokenizer,
    length: f64,
    maximum_length: f64,
) -> Result<(), Error> {
    let safe_length = safe_bound(length, maximum_length)?;
    t.ignore(safe_length);
    Ok(())
}

/// `checkBytes(buffer, headers)` (no offset, no mask): a read past `buffer` is
/// `undefined` and never equals a header byte.
pub(super) fn check_bytes(buffer: &[u8], headers: &[u8]) -> bool {
    headers
        .iter()
        .enumerate()
        .all(|(index, header)| buffer.get(index) == Some(header))
}

/// `createTokenizerView(tokenizer, length)` over a random-access tokenizer: positions
/// are relative to where the view starts, and a read past its `size` is a
/// `TokenizerBoundaryError` before the source is touched.
pub(super) struct View {
    start: u64,
    size: u64,
}

impl View {
    pub(super) fn new(t: &Tokenizer, size: u64) -> View {
        View {
            start: t.position,
            size,
        }
    }

    /// `view.position` (`source.position - start`).
    pub(super) fn position(&self, t: &Tokenizer) -> u64 {
        t.position - self.start
    }

    /// `view.remaining` (`size - position`).
    pub(super) fn remaining(&self, t: &Tokenizer) -> i128 {
        self.size as i128 - self.position(t) as i128
    }

    /// `translateRange(length, position)`.
    fn translate(&self, length: u64, position: u64) -> Result<u64, Error> {
        if position > self.size || length > self.size - position {
            return Err(Error::Boundary);
        }
        Ok(self.start + position)
    }

    /// `view.peekNumber(Token.UINT8)`.
    pub(super) fn peek_u8(&self, t: &Tokenizer) -> Result<u8, Error> {
        self.translate(1, self.position(t))?;
        t.peek_u8()
    }

    /// `view.readBuffer(target, {length})`.
    pub(super) fn read_buffer(
        &self,
        t: &mut Tokenizer,
        target: &mut [u8],
        length: usize,
    ) -> Result<usize, Error> {
        let absolute = self.translate(length as u64, self.position(t))?;
        t.read_buffer(target, length, Some(absolute), false)
    }

    /// `view.readToken(token)`.
    pub(super) fn read_token(&self, t: &mut Tokenizer, len: usize) -> Result<Vec<u8>, Error> {
        let absolute = self.translate(len as u64, self.position(t))?;
        t.read_token_at(len, absolute)
    }

    /// `view.ignore(length)`.
    pub(super) fn ignore(&self, t: &mut Tokenizer, length: u64) -> Result<u64, Error> {
        self.translate(length, self.position(t))?;
        Ok(t.ignore(length))
    }
}

/// `safeIgnore(view, length, {maximumLength})`.
pub(super) fn safe_ignore_view(
    t: &mut Tokenizer,
    view: &View,
    length: f64,
    maximum_length: f64,
) -> Result<(), Error> {
    let safe_length = safe_bound(length, maximum_length)?;
    view.ignore(t, safe_length)?;
    Ok(())
}
