use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_TEXT_PREVIEW_CHARS: usize = 2000;
const MAX_ATTACHMENT_READ_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttachmentKind {
    TextCode { preview: String },
    Image { width: u32, height: u32 },
    BinaryMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub path: PathBuf,
    pub file_name: String,
    pub size_bytes: u64,
    pub kind: AttachmentKind,
}

/// Classifies and manages drag-and-drop files/images attached to the chat composer.
#[derive(Debug, Default, Clone)]
pub struct AttachmentManager {
    items: Vec<Attachment>,
}

impl AttachmentManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[Attachment] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn remove(&mut self, index: usize) -> Option<Attachment> {
        if index < self.items.len() {
            Some(self.items.remove(index))
        } else {
            None
        }
    }

    /// Inspects a dropped file path and classifies it into image, text/code, or binary metadata.
    pub fn add_path(&mut self, path: &Path) -> Result<&Attachment, std::io::Error> {
        let meta = std::fs::metadata(path)?;
        let size_bytes = meta.len();
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        let kind = if matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
        ) {
            let (w, h) = image::image_dimensions(path).unwrap_or((0, 0));
            AttachmentKind::Image {
                width: w,
                height: h,
            }
        } else if size_bytes > MAX_ATTACHMENT_READ_BYTES {
            AttachmentKind::BinaryMetadata
        } else {
            let file = std::fs::File::open(path)?;
            let mut bytes = Vec::new();
            let mut limited = file.take(MAX_ATTACHMENT_READ_BYTES);
            limited.read_to_end(&mut bytes)?;
            if bytes.iter().take(2048).any(|&b| b == 0) {
                AttachmentKind::BinaryMetadata
            } else {
                let text = String::from_utf8_lossy(&bytes);
                let preview: String = text.chars().take(MAX_TEXT_PREVIEW_CHARS).collect();
                AttachmentKind::TextCode { preview }
            }
        };

        self.items.push(Attachment {
            path: path.to_path_buf(),
            file_name,
            size_bytes,
            kind,
        });
        Ok(self.items.last().expect("just pushed"))
    }

    /// Builds a clean prompt context prefix describing all attached files and images.
    pub fn build_prompt_context(&self) -> String {
        if self.items.is_empty() {
            return String::new();
        }
        let mut out = String::from("### Attached Files\n");
        for item in &self.items {
            match &item.kind {
                AttachmentKind::Image { width, height } => {
                    out.push_str(&format!(
                        "- [Image] `{}` ({}x{}, {} bytes)\n",
                        item.path.display(),
                        width,
                        height,
                        item.size_bytes
                    ));
                }
                AttachmentKind::TextCode { preview } => {
                    out.push_str(&format!(
                        "- [Text/Code] `{}` ({} bytes)\n```\n{}\n```\n",
                        item.path.display(),
                        item.size_bytes,
                        preview
                    ));
                }
                AttachmentKind::BinaryMetadata => {
                    out.push_str(&format!(
                        "- [Binary] `{}` ({} bytes)\n",
                        item.path.display(),
                        item.size_bytes
                    ));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn classifies_text_and_png_attachments() {
        let dir = tempdir().expect("tempdir");
        let code_path = dir.path().join("sample.rs");
        std::fs::write(&code_path, "fn main() { println!(\"hi\"); }\n").expect("write rs");

        let img_path = dir.path().join("shot.png");
        let img = image::RgbaImage::new(32, 16);
        img.save(&img_path).expect("save png");

        let mut mgr = AttachmentManager::new();
        let a1 = mgr.add_path(&code_path).expect("add code");
        assert!(matches!(a1.kind, AttachmentKind::TextCode { .. }));

        let a2 = mgr.add_path(&img_path).expect("add img");
        assert_eq!(
            a2.kind,
            AttachmentKind::Image {
                width: 32,
                height: 16
            }
        );

        let ctx = mgr.build_prompt_context();
        assert!(ctx.contains("sample.rs"));
        assert!(ctx.contains("32x16"));

        mgr.remove(0);
        assert_eq!(mgr.items().len(), 1);
    }
}
