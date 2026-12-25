pub mod manager;
pub mod models;
pub mod repository;
pub mod types;

pub use manager::FileManager;
pub use models::{File, FileListQuery, FileListResponse};
pub use repository::FileRepository;

use std::{fs::DirBuilder, io, path::Path};

/// Other accounts on the machine have no business in the database, the uploads or the exports.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(path)
        .map_err(|e| io::Error::new(e.kind(), format!("can't create {}: {e}", path.display())))
}
