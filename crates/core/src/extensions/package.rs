//! A built extension as files: taken from a zip or a folder, checked, and nothing more kept than it needs to run.

use super::compat::Fit;
use super::Manifest;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

/// Far above any real extension, far below what would fill a disk.
const MOST_BYTES: u64 = 600 << 20;
const MOST_FILES: usize = 60_000;
pub const MOST_DOWNLOAD: u64 = 200 << 20;

#[derive(Debug)]
pub struct Broken(pub String);
type Done<T> = Result<T, Broken>;
impl From<std::io::Error> for Broken {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}
impl From<zip::result::ZipError> for Broken {
    fn from(_: zip::result::ZipError) -> Self {
        Self(tr!("The download is damaged."))
    }
}
fn too_large() -> Broken {
    Broken(tr!("This extension is too large."))
}

/// Unpacks a downloaded archive. A path that leads out of the folder, or a link, fails the whole of it.
pub fn unpack(bytes: &[u8], to: &Path) -> Done<()> {
    let mut all = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    if all.len() > MOST_FILES {
        return Err(too_large());
    }
    let mut room = MOST_BYTES;
    for i in 0..all.len() {
        let mut file = all.by_index(i)?;
        let name = file.enclosed_name().filter(|n| is_plain(n)).ok_or_else(|| Broken(tr!("The download is damaged.")))?;
        if file.is_symlink() {
            return Err(Broken(tr!("The download is damaged.")));
        }
        let path = to.join(name);
        if file.is_dir() {
            std::fs::create_dir_all(path)?;
            continue;
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // Counted as it comes: what the archive says of a size proves nothing.
        let mut out = std::fs::File::create(path)?;
        let written = std::io::copy(&mut (&mut file).take(room + 1), &mut out)?;
        room = room.checked_sub(written).ok_or_else(too_large)?;
        out.flush()?;
    }
    Ok(())
}
/// No drive, no stream and no device: every part is a name.
fn is_plain(name: &Path) -> bool {
    name.components().all(|c| matches!(c, Component::Normal(n) if !n.to_string_lossy().contains([':', '\\'])))
}

/// The folder with the `package.json`: this one, or the only one in it.
pub fn root(folder: &Path) -> Option<PathBuf> {
    if folder.join("package.json").is_file() {
        return Some(folder.into());
    }
    let mut inside = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let one = inside.next().filter(|p| p.join("package.json").is_file())?;
    inside.next().is_none().then_some(one)
}
pub fn manifest(folder: &Path) -> Done<Manifest> {
    let text = std::fs::read_to_string(folder.join("package.json")).map_err(|_| Broken(tr!("There is no package.json in this folder.")))?;
    Manifest::parse(&text).ok_or_else(|| Broken(tr!("Its package.json doesn’t describe an extension.")))
}
/// The command's built file, which is where Raycast's own tools put it.
pub fn built(folder: &Path, command: &str) -> Option<PathBuf> {
    [folder.join(format!("{command}.js")), folder.join("dist").join(format!("{command}.js"))].into_iter().find(|p| p.is_file())
}

/// Copies what it needs to run: the manifest, the built commands, `assets` and the packages the build left beside them.
pub fn copy(from: &Path, to: &Path) -> Done<Manifest> {
    let manifest = manifest(from)?;
    let files: Vec<_> = manifest.commands.iter().map(|c| (built(from, &c.name), c)).collect();
    if let Some((_, c)) = files.iter().find(|(f, _)| f.is_none()) {
        return Err(Broken(tr!("“%@” isn’t built. Build the extension first.", c.title)));
    }
    std::fs::create_dir_all(to)?;
    let mut left = (MOST_BYTES, MOST_FILES);
    one(&from.join("package.json"), &to.join("package.json"), &mut left)?;
    for (file, command) in files {
        one(&file.expect("checked above"), &to.join(format!("{}.js", command.name)), &mut left)?;
    }
    for folder in ["assets", "node_modules"] {
        if from.join(folder).is_dir() {
            all(&from.join(folder), &to.join(folder), &mut left)?;
        }
    }
    // Some builds keep pieces the commands load later beside them.
    for e in std::fs::read_dir(from)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let is_code = [".js", ".cjs", ".wasm", ".node"].iter().any(|x| name.ends_with(x));
        if is_code && !to.join(&name).exists() && e.file_type().is_ok_and(|t| t.is_file()) {
            one(&e.path(), &to.join(name), &mut left)?;
        }
    }
    Ok(manifest)
}
fn all(from: &Path, to: &Path, left: &mut (u64, usize)) -> Done<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let (path, kind) = (e.path(), e.file_type()?);
        // A link could lead anywhere, and package managers' own only repeat what is here.
        if kind.is_dir() {
            all(&path, &to.join(e.file_name()), left)?;
        } else if kind.is_file() && path.extension().is_none_or(|x| x != "map") {
            one(&path, &to.join(e.file_name()), left)?;
        }
    }
    Ok(())
}
fn one(from: &Path, to: &Path, left: &mut (u64, usize)) -> Done<()> {
    let size = std::fs::copy(from, to)?;
    *left = (left.0.checked_sub(size).ok_or_else(too_large)?, left.1.checked_sub(1).ok_or_else(too_large)?);
    Ok(())
}

pub fn fit(folder: &Path, manifest: &Manifest) -> Fit {
    Fit::of(manifest, manifest.commands.iter().filter_map(|c| std::fs::read_to_string(built(folder, &c.name)?).ok()))
}
