use crate::error::{AppError, Result};

/// A kind of file that can be uploaded. The extension decides which one it is, whatever the
/// client says, and the contents have to agree.
#[derive(Debug)]
pub struct FileType {
    pub extension: &'static str,
    pub content_type: &'static str,
    looks_right: fn(&[u8]) -> bool,
}

const TYPES: &[FileType] = &[
    FileType {
        extension: "jpg",
        content_type: "image/jpeg",
        looks_right: |data| data.starts_with(b"\xFF\xD8\xFF"),
    },
    FileType {
        extension: "jpeg",
        content_type: "image/jpeg",
        looks_right: |data| data.starts_with(b"\xFF\xD8\xFF"),
    },
    FileType {
        extension: "png",
        content_type: "image/png",
        looks_right: |data| data.starts_with(b"\x89PNG\r\n\x1a\n"),
    },
    FileType {
        extension: "gif",
        content_type: "image/gif",
        looks_right: |data| data.starts_with(b"GIF8"),
    },
    FileType {
        extension: "webp",
        content_type: "image/webp",
        looks_right: |data| data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP"),
    },
    FileType {
        extension: "pdf",
        content_type: "application/pdf",
        looks_right: |data| data.starts_with(b"%PDF-"),
    },
    FileType {
        extension: "zip",
        content_type: "application/zip",
        looks_right: is_zip,
    },
    FileType {
        extension: "docx",
        content_type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        looks_right: is_zip,
    },
    FileType {
        extension: "xlsx",
        content_type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        looks_right: is_zip,
    },
    FileType {
        extension: "txt",
        content_type: "text/plain; charset=utf-8",
        looks_right: is_text,
    },
    FileType {
        extension: "csv",
        content_type: "text/csv; charset=utf-8",
        looks_right: is_text,
    },
    FileType {
        extension: "json",
        content_type: "application/json",
        looks_right: is_text,
    },
    FileType {
        extension: "xml",
        content_type: "application/xml",
        looks_right: is_text,
    },
];

fn is_zip(data: &[u8]) -> bool {
    data.starts_with(b"PK\x03\x04") || data.starts_with(b"PK\x05\x06")
}

fn is_text(data: &[u8]) -> bool {
    !data.contains(&0) && std::str::from_utf8(data).is_ok()
}

impl FileType {
    pub fn of(filename: &str, data: &[u8]) -> Result<&'static Self> {
        let extension = filename
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_lowercase())
            .unwrap_or_default();
        let file_type = TYPES
            .iter()
            .find(|known| known.extension == extension)
            .ok_or_else(|| {
                let known: Vec<&str> = TYPES.iter().map(|known| known.extension).collect();
                AppError::BadRequest(format!(
                    "The name has to end in one of: {}",
                    known.join(", ")
                ))
            })?;
        if !(file_type.looks_right)(data) {
            return Err(AppError::BadRequest(format!(
                "That isn't a {extension} file"
            )));
        }
        Ok(file_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_and_the_contents_have_to_agree() {
        assert_eq!(
            FileType::of("Photo.JPG", b"\xFF\xD8\xFF\xE0MZ")
                .unwrap()
                .content_type,
            "image/jpeg"
        );
        assert_eq!(
            FileType::of("notes.txt", "naïve <script>".as_bytes())
                .unwrap()
                .extension,
            "txt"
        );

        for (name, data) in [
            ("page.html", b"<script>".as_slice()),
            ("logo.svg", b"<svg onload=x>"),
            ("run.exe", b"MZ"),
            ("photo.jpg.exe", b"\xFF\xD8\xFF"),
            ("txt", b"hello"),
            ("photo.png", b"<script>"),
            ("notes.txt", b"\x7fELF\x00"),
            ("report.pdf", b""),
        ] {
            assert!(FileType::of(name, data).is_err(), "{name}");
        }
    }
}
