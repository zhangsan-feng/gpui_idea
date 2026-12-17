use super::BUFFER_SIZE;
use crate::domain::document::TextEncoding;
use anyhow::{Context, Result, bail};
use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{
    DecoderResult, Encoder, EncoderResult, Encoding, GB18030, GBK, UTF_8, UTF_16BE, UTF_16LE,
};
use std::borrow::Cow;

pub(super) fn decode(
    bytes: &[u8],
    requested: Option<&'static Encoding>,
    mut append: impl FnMut(&str) -> Result<()>,
) -> Result<TextEncoding> {
    let detected_bom = Encoding::for_bom(bytes);
    let codec = match requested {
        Some(codec) => codec,
        None => match detected_bom {
            Some((codec, _)) => codec,
            None => detect_without_bom(bytes)?,
        },
    };
    let prefix = detected_bom
        .filter(|(bom_codec, _)| *bom_codec == codec)
        .map_or(0, |(_, size)| size);
    let format = TextEncoding {
        codec,
        bom: prefix != 0,
    };
    let mut decoder = codec.new_decoder_without_bom_handling();
    let mut buffer = vec![0; BUFFER_SIZE];
    let mut remaining = &bytes[prefix..];
    loop {
        let (result, read, written) =
            decoder.decode_to_utf8_without_replacement(remaining, &mut buffer, true);
        if matches!(result, DecoderResult::Malformed(..)) {
            bail!(
                "文件包含无效的 {} 字节，请尝试以其他编码重新打开",
                format.label()
            );
        }
        append(std::str::from_utf8(&buffer[..written])?)?;
        if result == DecoderResult::InputEmpty {
            return Ok(format);
        }
        remaining = &remaining[read..];
    }
}

fn detect_without_bom(bytes: &[u8]) -> Result<&'static Encoding> {
    if bytes.contains(&0) {
        // Match the alternating zero bytes in UTF-16 with ASCII-heavy text.
        let sample = &bytes[..bytes.len().min(BUFFER_SIZE)];
        let (mut even_zeroes, mut odd_zeroes) = (0, 0);
        for pair in sample.chunks_exact(2) {
            even_zeroes += usize::from(pair[0] == 0 && pair[1].is_ascii_graphic());
            odd_zeroes += usize::from(pair[1] == 0 && pair[0].is_ascii_graphic());
        }
        let pairs = sample.len() / 2;
        if bytes.len() % 2 == 0 && pairs >= 2 {
            if even_zeroes >= pairs.div_ceil(2) && odd_zeroes == 0 {
                return Ok(UTF_16BE);
            }
            if odd_zeroes >= pairs.div_ceil(2) && even_zeroes == 0 {
                return Ok(UTF_16LE);
            }
        }
        bail!("文件包含空字节。若为无 BOM 的 UTF-16 文本，请手动选择编码");
    }
    // ISO-2022-JP is ASCII on disk and marks its shifts with escape sequences.
    let iso_2022 = bytes
        .windows(3)
        .any(|window| matches!(window, b"\x1b$B" | b"\x1b$@"));
    if !iso_2022 && std::str::from_utf8(bytes).is_ok() {
        return Ok(UTF_8);
    }
    if bytes.iter().any(|byte| {
        byte.is_ascii_control() && !matches!(*byte, b'\t' | b'\n' | b'\r' | 0x0c | 0x1b)
    }) {
        bail!("文件包含二进制控制字节，无法自动识别文本编码");
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    let codec = detector.guess(None, Utf8Detection::Deny);
    if codec == GBK && contains_gb18030_sequence(bytes) {
        return Ok(GB18030);
    }
    Ok(codec)
}

fn contains_gb18030_sequence(bytes: &[u8]) -> bool {
    bytes
        .windows(4)
        .any(|window| matches!(window, [0x81..=0xfe, b'0'..=b'9', 0x81..=0xfe, b'0'..=b'9']))
}

pub(super) fn bom(format: TextEncoding) -> &'static [u8] {
    match (format.codec.name(), format.bom) {
        ("UTF-8", true) => &[0xef, 0xbb, 0xbf],
        ("UTF-16LE", true) => &[0xff, 0xfe],
        ("UTF-16BE", true) => &[0xfe, 0xff],
        _ => &[],
    }
}

pub(super) fn encode_chunk(
    format: TextEncoding,
    encoder: &mut Encoder,
    text: &str,
    bytes: &mut Vec<u8>,
    last: bool,
) -> Result<()> {
    let text = if text.contains('\r') {
        Cow::Owned(text.replace('\r', ""))
    } else {
        Cow::Borrowed(text)
    };
    let codec = format.codec;
    if codec == UTF_16LE || codec == UTF_16BE {
        let capacity = text.len().checked_mul(2).context("文档过大")?;
        bytes
            .try_reserve(capacity)
            .context("无法分配文档保存缓冲")?;
        for unit in text.encode_utf16() {
            let pair = if codec == UTF_16LE {
                unit.to_le_bytes()
            } else {
                unit.to_be_bytes()
            };
            bytes.extend_from_slice(&pair);
        }
        return Ok(());
    }
    let capacity = encoder
        .max_buffer_length_from_utf8_without_replacement(text.len())
        .context("文档过大")?;
    bytes
        .try_reserve(capacity)
        .context("无法分配文档保存缓冲")?;
    match encoder
        .encode_from_utf8_to_vec_without_replacement(&text, bytes, last)
        .0
    {
        EncoderResult::InputEmpty => Ok(()),
        EncoderResult::Unmappable(character) => {
            bail!(
                "{} 无法表示字符 {character:?}（U+{:04X}）",
                format.label(),
                character as u32
            )
        }
        EncoderResult::OutputFull => bail!("文档保存缓冲不足"),
    }
}
