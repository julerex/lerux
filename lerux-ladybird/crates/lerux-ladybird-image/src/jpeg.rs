//! 8-bit baseline JPEG with Huffman coding and one frame.
//!
//! Sampling other than 1×1, progressive frames, and restart markers are
//! rejected. A grayscale image repeats the sample into B, G, and R.

use alloc::{vec, vec::Vec};

use crate::png::Image;

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Why [`decode_jpeg`] rejected the bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JpegError {
    /// The bytes are not a baseline Huffman JPEG this decoder accepts.
    Unsupported,
}

struct Huff {
    mincode: [i32; 17],
    maxcode: [i32; 17],
    valptr: [usize; 17],
    values: Vec<u8>,
}

struct Bits<'a> {
    data: &'a [u8],
    index: usize,
    /// Next bit in the current byte, 0 meaning the high bit.
    bit: u8,
}

struct Frame {
    width: u32,
    height: u32,
    /// Component id, horizontal/vertical sampling, quant table.
    components: Vec<(u8, u8, u8)>,
}

/// Decode one baseline JPEG into tightly packed B, G, R, A.
///
/// # Errors
///
/// Returns [`JpegError::Unsupported`] for anything other than an 8-bit
/// baseline scan with 1×1 sampling.
pub fn decode_jpeg(bytes: &[u8]) -> Result<Image, JpegError> {
    let mut rest = bytes;
    expect_marker(&mut rest, 0xd8)?;
    let mut quant = [[1i32; 64]; 4];
    let mut dc = [None, None, None, None];
    let mut ac = [None, None, None, None];
    let mut frame = None;
    loop {
        let marker = next_marker(&mut rest)?;
        if marker == 0xda {
            let scan = scan_header(&mut rest)?;
            let frame = frame.ok_or(JpegError::Unsupported)?;
            let pixels = decode_scan(rest, &frame, &scan, &quant, &dc, &ac)?;
            return Ok(Image::new(frame.width, frame.height, pixels));
        }
        let segment = segment(&mut rest)?;
        match marker {
            0xdb => read_quant(segment, &mut quant)?,
            0xc4 => read_huffman(segment, &mut dc, &mut ac)?,
            0xc0 => frame = Some(read_frame(segment)?),
            0xc1 | 0xc2 | 0xc3 | 0xc5 | 0xc6 | 0xc7 | 0xc9 | 0xca | 0xcb | 0xcd | 0xce | 0xcf => {
                return Err(JpegError::Unsupported)
            }
            _ => {}
        }
    }
}

fn expect_marker(rest: &mut &[u8], kind: u8) -> Result<(), JpegError> {
    if next_marker(rest)? == kind {
        Ok(())
    } else {
        Err(JpegError::Unsupported)
    }
}

fn next_marker(rest: &mut &[u8]) -> Result<u8, JpegError> {
    loop {
        let byte = take(rest)?;
        if byte != 0xff {
            continue;
        }
        while rest.first() == Some(&0xff) {
            *rest = &rest[1..];
        }
        let kind = take(rest)?;
        if kind != 0x00 {
            return Ok(kind);
        }
    }
}

fn segment<'a>(rest: &mut &'a [u8]) -> Result<&'a [u8], JpegError> {
    let length = u16::from_be_bytes([take(rest)?, take(rest)?]);
    let size = usize::from(length)
        .checked_sub(2)
        .ok_or(JpegError::Unsupported)?;
    if rest.len() < size {
        return Err(JpegError::Unsupported);
    }
    let (body, tail) = rest.split_at(size);
    *rest = tail;
    Ok(body)
}

fn take(rest: &mut &[u8]) -> Result<u8, JpegError> {
    let (byte, tail) = rest.split_first().ok_or(JpegError::Unsupported)?;
    *rest = tail;
    Ok(*byte)
}

fn read_quant(mut body: &[u8], tables: &mut [[i32; 64]; 4]) -> Result<(), JpegError> {
    while !body.is_empty() {
        let info = take(&mut body)?;
        if info >> 4 != 0 {
            return Err(JpegError::Unsupported);
        }
        let mut table = [0i32; 64];
        for slot in &mut table {
            *slot = i32::from(take(&mut body)?);
        }
        let id = usize::from(info & 0x0f);
        if id > 3 {
            return Err(JpegError::Unsupported);
        }
        tables[id] = table;
    }
    Ok(())
}

fn read_huffman(
    mut body: &[u8],
    dc: &mut [Option<Huff>; 4],
    ac: &mut [Option<Huff>; 4],
) -> Result<(), JpegError> {
    while !body.is_empty() {
        let info = take(&mut body)?;
        let mut counts = [0u8; 16];
        for count in &mut counts {
            *count = take(&mut body)?;
        }
        let total: usize = counts.iter().map(|count| usize::from(*count)).sum();
        if body.len() < total {
            return Err(JpegError::Unsupported);
        }
        let (values, tail) = body.split_at(total);
        body = tail;
        let table = Huff::build(&counts, values)?;
        let id = usize::from(info & 0x0f);
        if id > 3 {
            return Err(JpegError::Unsupported);
        }
        if info >> 4 == 0 {
            dc[id] = Some(table);
        } else {
            ac[id] = Some(table);
        }
    }
    Ok(())
}

fn read_frame(mut body: &[u8]) -> Result<Frame, JpegError> {
    if take(&mut body)? != 8 {
        return Err(JpegError::Unsupported);
    }
    let height = u16::from_be_bytes([take(&mut body)?, take(&mut body)?]);
    let width = u16::from_be_bytes([take(&mut body)?, take(&mut body)?]);
    let count = usize::from(take(&mut body)?);
    if count != 1 && count != 3 {
        return Err(JpegError::Unsupported);
    }
    let mut components = Vec::new();
    for _ in 0..count {
        let id = take(&mut body)?;
        let sampling = take(&mut body)?;
        if sampling != 0x11 {
            return Err(JpegError::Unsupported);
        }
        components.push((id, sampling, take(&mut body)?));
    }
    Ok(Frame {
        width: u32::from(width),
        height: u32::from(height),
        components,
    })
}

struct Scan {
    tables: Vec<(u8, u8)>,
}

fn scan_header(rest: &mut &[u8]) -> Result<Scan, JpegError> {
    let mut body = segment(rest)?;
    let count = usize::from(take(&mut body)?);
    let mut tables = Vec::new();
    for _ in 0..count {
        let id = take(&mut body)?;
        tables.push((id, take(&mut body)?));
    }
    let _spectral = [take(&mut body)?, take(&mut body)?, take(&mut body)?];
    Ok(Scan { tables })
}

fn decode_scan(
    data: &[u8],
    frame: &Frame,
    scan: &Scan,
    quant: &[[i32; 64]; 4],
    dc_tables: &[Option<Huff>; 4],
    ac_tables: &[Option<Huff>; 4],
) -> Result<Vec<u8>, JpegError> {
    if frame.width == 0
        || frame.height == 0
        || !frame.width.is_multiple_of(8)
        || !frame.height.is_multiple_of(8)
    {
        return Err(JpegError::Unsupported);
    }
    frame_fits(frame)?;
    let mut bits = Bits {
        data,
        index: 0,
        bit: 0,
    };
    let mut pred = [0i32; 4];
    let blocks_x = usize::try_from(frame.width / 8).map_err(|_| JpegError::Unsupported)?;
    let blocks_y = usize::try_from(frame.height / 8).map_err(|_| JpegError::Unsupported)?;
    let mut planes = vec![vec![0u8; blocks_x * blocks_y * 64]; frame.components.len()];
    for row in 0..blocks_y {
        for column in 0..blocks_x {
            for (index, component) in frame.components.iter().enumerate() {
                let (dc_id, ac_id) = table_ids(scan, component.0)?;
                let dc = dc_tables[dc_id].as_ref().ok_or(JpegError::Unsupported)?;
                let ac = ac_tables[ac_id].as_ref().ok_or(JpegError::Unsupported)?;
                let quant_id = usize::from(component.2);
                if quant_id > 3 {
                    return Err(JpegError::Unsupported);
                }
                let block = one_block(&mut bits, dc, ac, &quant[quant_id], pred[index])?;
                pred[index] = block.0;
                let start = (row * blocks_x + column) * 64;
                planes[index][start..start + 64].copy_from_slice(&block.1);
            }
        }
    }
    pack(frame, &planes, blocks_x)
}

fn table_ids(scan: &Scan, component: u8) -> Result<(usize, usize), JpegError> {
    let (_, selector) = scan
        .tables
        .iter()
        .find(|(id, _)| *id == component)
        .ok_or(JpegError::Unsupported)?;
    let dc = usize::from(selector >> 4);
    let ac = usize::from(selector & 0x0f);
    if dc > 3 || ac > 3 {
        return Err(JpegError::Unsupported);
    }
    Ok((dc, ac))
}

fn one_block(
    bits: &mut Bits<'_>,
    dc: &Huff,
    ac: &Huff,
    quant: &[i32; 64],
    predicted: i32,
) -> Result<(i32, [u8; 64]), JpegError> {
    let mut freq = [0i32; 64];
    let category = bits.symbol(dc)?;
    let value = predicted + bits.receive(category)?;
    freq[0] = value * quant[0];
    let mut index = 1;
    while index < 64 {
        let symbol = bits.symbol(ac)?;
        if symbol == 0 {
            break;
        }
        let run = usize::from(symbol >> 4);
        let size = symbol & 0x0f;
        if size == 0 {
            index += 16;
            continue;
        }
        index += run;
        if index >= 64 {
            return Err(JpegError::Unsupported);
        }
        // DQT bytes are stored in scan order, and `index` is that scan slot.
        freq[ZIGZAG[index]] = bits.receive(size)? * quant[index];
        index += 1;
    }
    Ok((value, idct(&freq)))
}

/// The pixel page is one page. A larger frame is rejected before either
/// buffer is allocated, so the 1 MiB decoder heap is not asked for it.
fn frame_fits(frame: &Frame) -> Result<(), JpegError> {
    let width = usize::try_from(frame.width).map_err(|_| JpegError::Unsupported)?;
    let height = usize::try_from(frame.height).map_err(|_| JpegError::Unsupported)?;
    let samples = width.checked_mul(height).ok_or(JpegError::Unsupported)?;
    let pixels = samples.checked_mul(4).ok_or(JpegError::Unsupported)?;
    let plane = (width / 8)
        .checked_mul(height / 8)
        .and_then(|blocks| blocks.checked_mul(64))
        .and_then(|bytes| bytes.checked_mul(frame.components.len()))
        .ok_or(JpegError::Unsupported)?;
    if pixels > crate::PIXEL_CAP || plane > crate::PIXEL_CAP {
        return Err(JpegError::Unsupported);
    }
    Ok(())
}

fn pack(frame: &Frame, planes: &[Vec<u8>], blocks_x: usize) -> Result<Vec<u8>, JpegError> {
    frame_fits(frame)?;
    let width = usize::try_from(frame.width).map_err(|_| JpegError::Unsupported)?;
    let height = usize::try_from(frame.height).map_err(|_| JpegError::Unsupported)?;
    let mut pixels = vec![0u8; width * height * 4];
    for y in 0..height {
        for x in 0..width {
            let block = (y / 8) * blocks_x + x / 8;
            let offset = block * 64 + (y % 8) * 8 + x % 8;
            let sample = |plane: usize| {
                planes
                    .get(plane)
                    .and_then(|plane| plane.get(offset))
                    .copied()
            };
            let (b, g, r) = if planes.len() == 1 {
                let gray = sample(0).ok_or(JpegError::Unsupported)?;
                (gray, gray, gray)
            } else {
                ycbcr(
                    sample(0).ok_or(JpegError::Unsupported)?,
                    sample(1).ok_or(JpegError::Unsupported)?,
                    sample(2).ok_or(JpegError::Unsupported)?,
                )
            };
            let pixel = (y * width + x) * 4;
            pixels[pixel] = b;
            pixels[pixel + 1] = g;
            pixels[pixel + 2] = r;
            pixels[pixel + 3] = 0xff;
        }
    }
    Ok(pixels)
}

fn ycbcr(y: u8, cb: u8, cr: u8) -> (u8, u8, u8) {
    let y = i32::from(y);
    let cb = i32::from(cb) - 128;
    let cr = i32::from(cr) - 128;
    let r = clamp_u8(y + (45_765 * cr) / 32_768);
    let g = clamp_u8(y - (11_124 * cb + 23_422 * cr) / 32_768);
    let b = clamp_u8(y + (58_065 * cb) / 32_768);
    (b, g, r)
}

fn idct(freq: &[i32; 64]) -> [u8; 64] {
    let mut pixels = [0u8; 64];
    for y in 0..8 {
        for x in 0..8 {
            let mut acc = 0i64;
            for v in 0..8 {
                for u in 0..8 {
                    let coeff = i64::from(freq[v * 8 + u]);
                    if coeff == 0 {
                        continue;
                    }
                    let cu = if u == 0 { 2896 } else { 4096 };
                    let cv = if v == 0 { 2896 } else { 4096 };
                    acc += cu * cv * coeff * i64::from(COS[x][u]) * i64::from(COS[y][v]);
                }
            }
            let sample = div_round(acc, 4096i64.pow(4) * 4) + 128;
            pixels[y * 8 + x] = clamp_u8(sample);
        }
    }
    pixels
}

fn div_round(value: i64, divisor: i64) -> i32 {
    let half = divisor / 2;
    let rounded = if value >= 0 {
        value + half
    } else {
        value - half
    } / divisor;
    i32::try_from(rounded).unwrap_or(0)
}

fn clamp_u8(value: i32) -> u8 {
    u8::try_from(value.clamp(0, 255)).unwrap_or(0)
}

impl Huff {
    fn build(counts: &[u8; 16], values: &[u8]) -> Result<Self, JpegError> {
        let mut lengths = Vec::new();
        for (index, count) in counts.iter().enumerate() {
            lengths.extend(core::iter::repeat_n(index + 1, usize::from(*count)));
        }
        if lengths.len() != values.len() {
            return Err(JpegError::Unsupported);
        }
        let mut mincode = [-1i32; 17];
        let mut maxcode = [-1i32; 17];
        let mut valptr = [0usize; 17];
        let mut code = 0i32;
        let mut previous = lengths.first().copied().unwrap_or(0);
        for (index, length) in lengths.iter().copied().enumerate() {
            if length != previous {
                code <<= length - previous;
                previous = length;
            }
            if mincode[length] < 0 {
                mincode[length] = code;
                valptr[length] = index;
            }
            maxcode[length] = code;
            code += 1;
        }
        Ok(Self {
            mincode,
            maxcode,
            valptr,
            values: values.to_vec(),
        })
    }
}

impl Bits<'_> {
    fn symbol(&mut self, table: &Huff) -> Result<u8, JpegError> {
        let mut code = 0i32;
        for length in 1..=16 {
            code = (code << 1) | i32::from(self.bit()?);
            if code <= table.maxcode[length] && table.mincode[length] >= 0 {
                let index = table.valptr[length]
                    + usize::try_from(code - table.mincode[length])
                        .map_err(|_| JpegError::Unsupported)?;
                return table
                    .values
                    .get(index)
                    .copied()
                    .ok_or(JpegError::Unsupported);
            }
        }
        Err(JpegError::Unsupported)
    }

    fn receive(&mut self, category: u8) -> Result<i32, JpegError> {
        if category == 0 {
            return Ok(0);
        }
        let mut value = 0i32;
        for _ in 0..category {
            value = (value << 1) | i32::from(self.bit()?);
        }
        let magnitude = 1i32 << (category - 1);
        if value < magnitude {
            Ok(value - ((1i32 << category) - 1))
        } else {
            Ok(value)
        }
    }

    fn bit(&mut self) -> Result<u8, JpegError> {
        let byte = *self.data.get(self.index).ok_or(JpegError::Unsupported)?;
        let bit = (byte >> (7 - self.bit)) & 1;
        self.bit += 1;
        if self.bit == 8 {
            self.advance(byte)?;
        }
        Ok(bit)
    }

    fn advance(&mut self, byte: u8) -> Result<(), JpegError> {
        self.bit = 0;
        self.index += 1;
        if byte != 0xff {
            return Ok(());
        }
        if self.data.get(self.index) != Some(&0x00) {
            return Err(JpegError::Unsupported);
        }
        self.index += 1;
        Ok(())
    }
}

/// `round(cos((2x+1) * u * pi / 16) * 4096)`.
const COS: [[i32; 8]; 8] = [
    [4096, 4017, 3784, 3406, 2896, 2276, 1567, 799],
    [4096, 3406, 1567, -799, -2896, -4017, -3784, -2276],
    [4096, 2276, -1567, -4017, -2896, 799, 3784, 3406],
    [4096, 799, -3784, -2276, 2896, 3406, -1567, -4017],
    [4096, -799, -3784, 2276, 2896, -3406, -1567, 4017],
    [4096, -2276, -1567, 4017, -2896, -799, 3784, -3406],
    [4096, -3406, 1567, 799, -2896, 4017, -3784, 2276],
    [4096, -4017, 3784, -3406, 2896, -2276, 1567, -799],
];
