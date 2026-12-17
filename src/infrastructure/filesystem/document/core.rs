use super::{BUFFER_SIZE, LoadedFile, TextDecoder};
use crate::domain::document::{DocumentDataContextSnapshot, LineEnding, TextFormat};
use anyhow::{Context, Result, bail};
use encoding_rs::Encoding;
use ropey::RopeBuilder;
use std::{
    fs,
    io::{BufReader, ErrorKind, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

use super::super::MAX_TEXT_LINES as MAX_LINES;

fn validate(root: &Path, path: &Path) -> Result<()> {
    let relative = path.strip_prefix(root).context("文件不在当前项目目录内")?;
    super::super::core::path::resolve(root, relative, false)?;
    Ok(())
}

impl TextDecoder {
    fn new() -> Self {
        Self {
            builder: RopeBuilder::new(),
            initial_text: String::new(),
            pending_cr: false,
            lf_count: 0,
            crlf_count: 0,
            line_breaks: 0,
            has_tail: false,
        }
    }

    fn append(&mut self, text: &str) -> Result<()> {
        let mut normalized = String::with_capacity(text.len());
        for ch in text.chars() {
            if ch == '\0' {
                bail!("二进制文件不能作为文本编辑");
            }
            if self.pending_cr {
                if ch != '\n' {
                    bail!("当前不支持单独 CR 换行，请先转换为 LF 或 CRLF");
                }
                self.pending_cr = false;
                self.crlf_count += 1;
                normalized.push('\n');
                self.line_breaks += 1;
                self.has_tail = false;
            } else {
                match ch {
                    '\r' => self.pending_cr = true,
                    '\n' => {
                        self.lf_count += 1;
                        normalized.push(ch);
                        self.line_breaks += 1;
                        self.has_tail = false;
                    }
                    _ => {
                        normalized.push(ch);
                        self.has_tail = true;
                    }
                }
            }
            if self.line_breaks + usize::from(self.has_tail) > MAX_LINES {
                bail!("编辑器暂支持不超过 50000 行的文件");
            }
        }
        self.builder.append(&normalized);
        self.initial_text.push_str(&normalized);
        Ok(())
    }
}

pub(super) fn read(
    root: &Path,
    path: &Path,
    encoding_override: Option<&'static Encoding>,
) -> Result<LoadedFile> {
    validate(root, path)?;
    let file = fs::File::open(path).with_context(|| format!("无法打开 {}", path.display()))?;
    if !file.metadata()?.is_file() {
        bail!("请拖入普通文本文件，目录暂不支持拖入打开");
    }
    let mut reader = BufReader::with_capacity(BUFFER_SIZE, file);
    let mut buffer = vec![0u8; BUFFER_SIZE];
    let mut bytes = Vec::new();
    let mut chunks = 0;
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error).context("分块读取文档失败"),
        };
        if count == 0 {
            break;
        }
        bytes
            .try_reserve(count)
            .context("文档过大，无法分配读取缓冲")?;
        bytes.extend_from_slice(&buffer[..count]);
        chunks += 1;
    }
    let mut decoder = TextDecoder::new();
    let encoding =
        super::encoding::decode(&bytes, encoding_override, |text| decoder.append(text))?;
    if decoder.pending_cr {
        bail!("当前不支持单独 CR 换行，请先转换为 LF 或 CRLF");
    }
    let format = TextFormat {
        encoding,
        line_ending: LineEnding::Lf,
    };
    if decoder.lf_count > 0 && decoder.crlf_count > 0 {
        tracing::debug!(path = %path.display(), lf = decoder.lf_count,
            crlf = decoder.crlf_count, line_ending = ?format.line_ending,
            "mixed line endings normalized for editing");
    }
    tracing::debug!(path = %path.display(), encoding = encoding.label(), bytes = bytes.len(), chunks,
        buffer_bytes = BUFFER_SIZE, "document loaded with buffered chunks");
    let text = decoder.builder.finish();
    let document = DocumentDataContextSnapshot {
        formatted_revision: None,
        path: path.to_path_buf(),
        scope_root: root.to_path_buf(),
        saved_text: text.clone(),
        text,
        revision: 0,
        saved_revision: 0,
        saving: false,
        save_error: None,
        disk_bytes: bytes.into(),
        format,
        encoding_override,
    };
    Ok(LoadedFile {
        document,
        initial_text: decoder.initial_text,
    })
}

fn encode_document(root: &Path, document: &DocumentDataContextSnapshot) -> Result<(PathBuf, Vec<u8>)> {
    validate(root, &document.path)?;
    let encoding = document.format.encoding;
    let mut bytes = super::encoding::bom(encoding).to_vec();
    let mut encoder = encoding.codec.new_encoder();
    let mut line_breaks = 0;
    // Encode Rope chunks without allocating a second whole-document String.
    for chunk in document.text.chunks() {
        if chunk.is_empty() {
            continue;
        }
        let newlines = chunk.bytes().filter(|byte| *byte == b'\n').count();
        line_breaks += newlines;
        let has_tail = !chunk.ends_with('\n');
        if line_breaks + usize::from(has_tail) > MAX_LINES {
            bail!("编辑内容超过 50000 行，正文仍保留在内存中");
        }
        super::encoding::encode_chunk(encoding, &mut encoder, chunk, &mut bytes, false)?;
    }
    super::encoding::encode_chunk(encoding, &mut encoder, "", &mut bytes, true)?;
    if encoding.codec != encoding_rs::UTF_8
        && encoding.codec != encoding_rs::UTF_16LE
        && encoding.codec != encoding_rs::UTF_16BE
    {
        let mut original = document
            .text
            .chunks()
            .flat_map(str::chars)
            .filter(|character| *character != '\r');
        super::encoding::decode(&bytes, Some(encoding.codec), |text| {
            // Some legacy encoders map distinct characters to identical bytes.
            for character in text.chars() {
                if original.next() != Some(character) {
                    bail!("{} 无法无损保存正文，请选择其他编码", encoding.label());
                }
            }
            Ok(())
        })?;
        if original.next().is_some() {
            bail!("{} 无法无损保存正文，请选择其他编码", encoding.label());
        }
    }
    let relative = document
        .path
        .strip_prefix(root)
        .context("文件不在项目目录内")?
        .to_owned();
    Ok((relative, bytes))
}

pub(super) fn save(root: &Path, document: &DocumentDataContextSnapshot) -> Result<Arc<[u8]>> {
    let (relative, bytes) = encode_document(root, document)?;
    // The common block writer rechecks the entire disk baseline in 64 KiB blocks
    // under its write handle, then patches changed regions with rollback support.
    super::super::core::write_file(root, &relative, &bytes, &document.disk_bytes)?;
    tracing::debug!(path = %document.path.display(), bytes = bytes.len(),
        "document saved from rope chunks");
    Ok(bytes.into())
}

pub(super) fn save_elevated(
    root: &Path,
    document: &DocumentDataContextSnapshot,
) -> Result<Arc<[u8]>> {
    let (relative, bytes) = encode_document(root, document)?;
    super::elevated::save_elevated(root, &relative, &bytes, &document.disk_bytes)?;
    tracing::debug!(path = %document.path.display(), bytes = bytes.len(),
        "document saved with administrator privileges from rope chunks");
    Ok(bytes.into())
}
