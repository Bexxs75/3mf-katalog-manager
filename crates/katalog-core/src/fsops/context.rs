use super::*;
use std::{
    collections::HashSet,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Identity {
    pub dev: u64,
    pub ino: u64,
}
impl Identity {
    pub fn of(d: &Directory) -> Result<Self> {
        let m = d.metadata()?;
        Ok(Self {
            dev: m.dev(),
            ino: m.ino(),
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    Upload,
    CatalogBase,
    Forbidden,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access<'a> {
    Source,
    MoveTarget,
    RenameTarget,
    RestoreTarget,
    Trash,
    Directory,
    Companion(CompanionPath<'a>),
}

// Only file operations holding a catalog model or its journal snapshot can
// request this access. Never infer permission from an "_extras" suffix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanionPath<'a> {
    model: &'a str,
    directory: bool,
}

impl<'a> Access<'a> {
    pub(super) fn extras(model: &'a str) -> Self {
        Self::Companion(CompanionPath {
            model,
            directory: true,
        })
    }
    pub(super) fn companion(model: &'a str) -> Self {
        Self::Companion(CompanionPath {
            model,
            directory: false,
        })
    }
}
pub struct Root {
    pub path: PathBuf,
    /// The same text as `path`, parsed once; all database paths are matched against this.
    pub native: NativePath,
    pub handle: Directory,
    pub trash: Directory,
    pub identity: Identity,
    mount: Option<u64>,
}
struct Protected {
    path: PathBuf,
    handle: Directory,
    identity: Identity,
    kind: Protection,
    ancestors: HashSet<Identity>,
}
/// Construct once at startup (B), before accepting requests. Handles remain pinned.
/// Only canonical startup paths are accepted; database paths are never canonicalized.
pub struct FsContext {
    pub desktop_trash: Option<DesktopTrashPurge>,
    pub roots: Vec<Root>,
    protected: Vec<Protected>,
}
pub struct Resolved {
    pub root: usize,
    pub relative: String,
    pub parent: Directory,
    pub name: String,
}
/// Check read-only roots using handle ancestry and mount aliases, without creating trash.
pub fn validate_source_roots(roots: &[PathBuf], forbidden: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mounts = mount_locations()?;
    let mut checked: Vec<(PathBuf, Directory)> = Vec::new();
    for root in roots {
        let path = root.canonicalize()?;
        lexical(path.to_str().ok_or(Error::PathUnresolvable)?)?;
        let handle = Directory::open(&path)?;
        let identity = Identity::of(&handle)?;
        let ancestors = ancestor_ids(&handle)?;
        for blocked in forbidden.iter().chain(checked.iter().map(|(path, _)| path)) {
            // Missing trash directories still reserve their future location. Resolve
            // the existing ancestor first so aliases cannot bypass that reservation.
            let mut existing = blocked.as_path();
            let mut suffix = PathBuf::new();
            while match std::fs::symlink_metadata(existing) {
                Ok(_) => false,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
                Err(e) => return Err(e.into()),
            } {
                let name = existing.file_name().ok_or(Error::PathUnresolvable)?;
                suffix = PathBuf::from(name).join(suffix);
                existing = existing.parent().ok_or(Error::PathUnresolvable)?;
            }
            let existing = existing.canonicalize()?;
            let other = Directory::open(&existing)?;
            let target = existing.join(&suffix);
            if path.starts_with(&target) || target.starts_with(&path) {
                return Err(Error::Protected);
            }
            if suffix.as_os_str().is_empty() {
                if ancestor_ids(&other)?.contains(&identity)
                    || ancestors.contains(&Identity::of(&other)?)
                    || mount_alias_overlap(
                        &handle,
                        &path,
                        handle.mount_id()?,
                        &other,
                        &existing,
                        other.mount_id()?,
                        &mounts,
                    )?
                {
                    return Err(Error::Protected);
                }
            } else if handle.device()? == other.device()? {
                let source = mount_physical(&path, handle.mount_id()?, &mounts)?;
                let target = mount_physical(&existing, other.mount_id()?, &mounts)?.join(suffix);
                if source.starts_with(&target) || target.starts_with(&source) {
                    return Err(Error::Protected);
                }
            }
        }
        checked.push((path, handle));
    }
    Ok(checked.into_iter().map(|(path, _)| path).collect())
}

impl FsContext {
    pub fn new(roots: &[PathBuf], protected: &[(PathBuf, Protection)]) -> Result<Self> {
        let mounts = mount_locations()?;
        let mut protections = Vec::new();
        for (path, kind) in protected {
            let path = std::fs::canonicalize(path)?;
            let dir = Directory::open(&path)?;
            let identity = Identity::of(&dir)?;
            let mut ancestors = HashSet::new();
            let mut current = dir.try_clone()?;
            loop {
                let id = Identity::of(&current)?;
                if !ancestors.insert(id) {
                    break;
                }
                current = current.parent_handle()?;
            }
            protections.push(Protected {
                path,
                handle: dir,
                identity,
                kind: *kind,
                ancestors,
            });
        }
        let mut result: Vec<Root> = Vec::new();
        for path in roots {
            let path = std::fs::canonicalize(path)?;
            let text = path.to_str().ok_or(Error::PathUnresolvable)?;
            lexical(text)?;
            let native = NativePath::parse(text, Style::Posix)?;
            let handle = Directory::open(&path)?;
            let identity = Identity::of(&handle)?;
            let chain = ancestor_ids(&handle)?;
            if protections.iter().any(|p| {
                p.kind == Protection::Forbidden
                    && (p.ancestors.contains(&identity) || chain.contains(&p.identity))
            }) || result.iter().any(|r| {
                chain.contains(&r.identity)
                    || ancestor_ids(&r.handle).is_ok_and(|a| a.contains(&identity))
            }) {
                return Err(Error::Protected);
            }
            for p in &protections {
                if p.kind == Protection::Forbidden
                    && mount_alias_overlap(
                        &handle,
                        &path,
                        handle.mount_id()?,
                        &p.handle,
                        &p.path,
                        p.handle.mount_id()?,
                        &mounts,
                    )?
                {
                    return Err(Error::Protected);
                }
            }
            for r in &result {
                if mount_alias_overlap(
                    &handle,
                    &path,
                    handle.mount_id()?,
                    &r.handle,
                    &r.path,
                    r.mount,
                    &mounts,
                )? {
                    return Err(Error::Protected);
                }
            }
            if protections.iter().any(|p| {
                p.kind == Protection::Upload
                    && p.identity != identity
                    && chain.contains(&p.identity)
            }) {
                return Err(Error::Protected);
            }
            let trash = ensure_trash_dir(&handle)?;
            if trash.device()? != handle.device()?
                || different_mount(handle.mount_id()?, trash.mount_id()?)
            {
                return Err(Error::CrossDevice);
            }
            let mount = handle.mount_id()?;
            result.push(Root {
                path,
                native,
                handle,
                trash,
                identity,
                mount,
            });
        }
        Ok(Self {
            desktop_trash: None,
            roots: result,
            protected: protections,
        })
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_test(roots: &[PathBuf], protected: &[(PathBuf, Protection)]) -> Result<Self> {
        Self::new(roots, protected)
    }
    pub fn locate(&self, path: &str) -> Result<(usize, String)> {
        let p = NativePath::parse(path, Style::Posix)?;
        self.roots
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                p.relative_to(&r.native)
                    .ok()
                    .map(|rel| (i, rel.as_str().to_owned()))
            })
            .max_by_key(|(i, _)| self.roots[*i].native.segment_count())
            .ok_or(Error::PathUnresolvable)
    }
    /// Whether a file may be moved into this folder. Uses the move's own target check, so the
    /// folder list never offers a destination the operation would refuse as protected.
    /// Folders that cannot be inspected (missing, outside the roots) stay open to the operation.
    pub fn accepts_moves_into(&self, folder_path: &str) -> bool {
        let probe = paths::join_unchecked(folder_path, ".move-target-probe");
        !matches!(
            self.resolve(&probe, Access::MoveTarget),
            Err(Error::Protected)
        )
    }
    pub fn resolve(&self, path: &str, access: Access) -> Result<Resolved> {
        let (root, relative) = self.locate(path)?;
        self.resolve_relative(root, &relative, access)
    }
    pub fn resolve_relative(
        &self,
        root: usize,
        relative: &str,
        access: Access,
    ) -> Result<Resolved> {
        if relative.starts_with('/') {
            return Err(Error::PathUnresolvable);
        }
        components(relative)?;
        let r = self.roots.get(root).ok_or(Error::PathUnresolvable)?;
        let parts: Vec<_> = relative.split('/').collect();
        let mut parent = r.handle.try_clone()?;
        let directory = matches!(
            access,
            Access::Directory
                | Access::Companion(CompanionPath {
                    directory: true,
                    ..
                })
        );
        let companion_depth = match access {
            Access::Companion(c) => {
                let extras = crate::companions::extras_dir_for(Path::new(c.model))
                    .ok_or(Error::PathUnresolvable)?;
                let path = r.path.join(relative);
                let folder = if c.directory {
                    Some(path.as_path())
                } else {
                    path.parent()
                };
                if folder != Some(extras.as_path()) {
                    return Err(Error::Protected);
                }
                Some(if c.directory { 1 } else { 2 })
            }
            _ => None,
        };
        let mut in_upload = self
            .protected
            .iter()
            .any(|p| p.kind == Protection::Upload && p.identity == r.identity);
        let upload_allowed = |remaining| match companion_depth {
            Some(depth) => remaining == depth,
            None => !matches!(access, Access::MoveTarget | Access::Directory),
        };
        if in_upload && !upload_allowed(parts.len()) {
            return Err(Error::Protected);
        }
        for (index, part) in parts[..parts.len() - 1].iter().enumerate() {
            if in_upload && access != Access::Trash && companion_depth.is_none() {
                return Err(Error::Protected);
            }
            parent = parent.open_dir(part)?;
            let id = Identity::of(&parent)?;
            if id.dev != r.identity.dev || different_mount(r.mount, parent.mount_id()?) {
                return Err(Error::CrossDevice);
            }
            if id == Identity::of(&r.trash)? && access != Access::Trash {
                return Err(Error::Protected);
            }
            if self.roots.iter().any(|other| other.identity == id) {
                return Err(Error::Protected);
            }
            for p in &self.protected {
                if id == p.identity {
                    match p.kind {
                        Protection::Forbidden => return Err(Error::Protected),
                        Protection::Upload => {
                            if in_upload || !upload_allowed(parts.len() - index - 1) {
                                return Err(Error::Protected);
                            }
                            in_upload = true;
                        }
                        Protection::CatalogBase => (),
                    }
                }
            }
        }
        if access == Access::Trash
            && (parts.len() != 2 || Identity::of(&parent)? != Identity::of(&r.trash)?)
        {
            return Err(Error::TrashForeign);
        }
        let name = parts.last().unwrap().to_string();
        let entry = match parent.entry_identity(&name) {
            Ok(id) => Some(id),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        if let Some((dev, ino)) = entry {
            let id = Identity { dev, ino };
            if self.roots.iter().any(|r| r.identity == id)
                || id == Identity::of(&r.trash)?
                || self
                    .protected
                    .iter()
                    .any(|p| p.identity == id || (directory && p.ancestors.contains(&id)))
            {
                return Err(Error::Protected);
            }
        }
        Ok(Resolved {
            root,
            relative: relative.to_owned(),
            parent,
            name,
        })
    }
    pub fn absolute(&self, r: &Resolved) -> String {
        let relative =
            RelPath::parse(&r.relative).expect("a resolved path is a valid relative path");
        self.roots[r.root]
            .native
            .join(&relative)
            .expect("a resolved path is valid below its root")
            .as_str()
            .to_owned()
    }
}
impl Root {
    /// Whether a journal's root text names this root.
    pub fn is_at(&self, root_text: &str) -> bool {
        paths::same_place(root_text, self.native.as_str())
    }
}
fn different_mount(a: Option<u64>, b: Option<u64>) -> bool {
    matches!((a,b), (Some(a),Some(b)) if a != b)
}
fn ancestor_ids(dir: &Directory) -> Result<HashSet<Identity>> {
    let mut d = dir.try_clone()?;
    let mut ids = HashSet::new();
    while ids.insert(Identity::of(&d)?) {
        d = d.parent_handle()?;
    }
    Ok(ids)
}
fn components(path: &str) -> Result<()> {
    RelPath::parse(path).map(|_| ())
}
fn lexical(path: &str) -> Result<()> {
    NativePath::parse(path, Style::Posix).map(|_| ())
}
pub fn ensure_trash_dir(root: &Directory) -> Result<Directory> {
    match root.mkdir(TRASH, 0o700) {
        Ok(()) => root.sync()?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let trash = root.open_dir(TRASH)?;
    let m = trash.metadata()?;
    if m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o7777 != 0o700 {
        return Err(Error::Protected);
    }
    Ok(trash)
}

#[cfg(test)]
#[path = "parity_path_tests.rs"]
mod parity_path_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_identity_aliases_and_ancestors_use_handles() {
        let root = crate::unique_test_dir("fsops_protected");
        std::fs::create_dir_all(root.join("parent/upload")).unwrap();
        std::fs::create_dir_all(root.join("catalog/child")).unwrap();
        let mut ctx = FsContext::for_test(
            std::slice::from_ref(&root),
            &[
                (root.join("parent/upload"), Protection::Upload),
                (root.join("catalog"), Protection::CatalogBase),
            ],
        )
        .unwrap();
        for path in ["parent", "parent/upload", "catalog"] {
            assert!(matches!(
                ctx.resolve(root.join(path).to_str().unwrap(), Access::Directory),
                Err(Error::Protected)
            ));
        }
        assert!(ctx
            .resolve(
                root.join("catalog/child/x").to_str().unwrap(),
                Access::MoveTarget
            )
            .is_ok());
        assert!(ctx
            .resolve(
                root.join("parent/upload/x").to_str().unwrap(),
                Access::Source
            )
            .is_ok());
        // Simulate an alias resolving to the forbidden handle identity, not its startup path.
        ctx.protected[0].kind = Protection::Forbidden;
        assert!(matches!(
            ctx.resolve(
                root.join("parent/upload/x").to_str().unwrap(),
                Access::Source
            ),
            Err(Error::Protected)
        ));
        ctx.roots[0].mount = Some(u64::MAX);
        assert!(matches!(
            ctx.resolve(root.join("catalog/x").to_str().unwrap(), Access::Source),
            Err(Error::CrossDevice)
        ));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn move_targets_follow_the_move_rule() {
        let root = crate::unique_test_dir("fsops_move_targets");
        std::fs::create_dir_all(root.join("parent/upload/sub")).unwrap();
        std::fs::create_dir_all(root.join("catalog/child")).unwrap();
        let ctx = FsContext::for_test(
            std::slice::from_ref(&root),
            &[
                (root.join("parent/upload"), Protection::Upload),
                (root.join("catalog"), Protection::CatalogBase),
            ],
        )
        .unwrap();
        let ok = |p: &str| ctx.accepts_moves_into(root.join(p).to_str().unwrap());
        assert!(ok("catalog/child"));
        assert!(ok("catalog"));
        assert!(ok("parent"));
        assert!(!ok("parent/upload"));
        assert!(!ok("parent/upload/sub"));
        assert!(!ok(TRASH));
        // Unknown or missing folders are left to the operation itself.
        assert!(ok("missing"));
        // The answer matches what a real move target resolution says.
        for p in ["catalog/child", "parent/upload", "parent/upload/sub", TRASH] {
            let real = ctx.resolve(root.join(p).join("x").to_str().unwrap(), Access::MoveTarget);
            assert_eq!(ok(p), !matches!(real, Err(Error::Protected)), "{p}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn overlapping_roots_non_utf8_and_symlink_trash_are_rejected() {
        use std::os::unix::{ffi::OsStringExt, fs::symlink};
        let root = crate::unique_test_dir("fsops_startup");
        std::fs::create_dir(root.join("sub")).unwrap();
        assert!(FsContext::new(&[root.clone(), root.join("sub")], &[]).is_err());
        let bad = root.join(std::ffi::OsString::from_vec(vec![0xff]));
        std::fs::create_dir(&bad).unwrap();
        assert!(FsContext::new(&[bad], &[]).is_err());
        std::fs::remove_dir(root.join(TRASH)).unwrap();
        symlink(root.join("sub"), root.join(TRASH)).unwrap();
        assert!(ensure_trash_dir(&Directory::open(&root).unwrap()).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod mount_overlap_tests {
    use super::*;
    #[test]
    fn bind_descendant_overlap_is_confirmed_by_handle_identity() {
        let base = crate::unique_test_dir("mount_overlap");
        std::fs::create_dir_all(base.join("db/backups")).unwrap();
        let db = Directory::open(&base.join("db")).unwrap();
        let child = Directory::open(&base.join("db/backups")).unwrap();
        // Kernel mount metadata maps a virtual mountpoint to the descendant; handles are real.
        let mounts = vec![
            MountLocation {
                mount_id: 1,
                root: "/".into(),
                point: base.clone(),
            },
            MountLocation {
                mount_id: 2,
                root: "/db/backups".into(),
                point: "/alias".into(),
            },
        ];
        assert!(mount_alias_overlap(
            &db,
            &base.join("db"),
            Some(1),
            &child,
            Path::new("/alias"),
            Some(2),
            &mounts
        )
        .unwrap());
        assert!(mount_alias_overlap(
            &child,
            Path::new("/alias"),
            Some(2),
            &db,
            &base.join("db"),
            Some(1),
            &mounts
        )
        .unwrap());
        std::fs::create_dir(base.join("unrelated")).unwrap();
        let unrelated = Directory::open(&base.join("unrelated")).unwrap();
        assert!(!mount_alias_overlap(
            &unrelated,
            &base.join("unrelated"),
            Some(1),
            &child,
            Path::new("/alias"),
            Some(2),
            &mounts
        )
        .unwrap());
        std::fs::remove_dir_all(base).unwrap();
    }
}

// `..` crosses a bind mount at its destination. Mount metadata supplies candidate
// aliases; the final overlap decision is confirmed by opened (dev,ino), never text.
struct MountLocation {
    mount_id: u64,
    root: PathBuf,
    point: PathBuf,
}
fn mount_locations() -> Result<Vec<MountLocation>> {
    let text = std::fs::read_to_string("/proc/self/mountinfo")?;
    let mut out = Vec::new();
    for line in text.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() < 6 {
            return Err(Error::Unsupported);
        }
        out.push(MountLocation {
            mount_id: fields[0].parse().map_err(|_| Error::Unsupported)?,
            root: mount_path(fields[3])?,
            point: mount_path(fields[4])?,
        });
    }
    Ok(out)
}
fn mount_path(s: &str) -> Result<PathBuf> {
    let mut bytes = Vec::new();
    let mut input = s.as_bytes().iter().copied();
    while let Some(b) = input.next() {
        if b == b'\\' {
            let mut n = 0u16;
            for _ in 0..3 {
                let digit = input
                    .next()
                    .filter(|b| (b'0'..=b'7').contains(b))
                    .ok_or(Error::Unsupported)?;
                n = n * 8 + u16::from(digit - b'0');
            }
            bytes.push(u8::try_from(n).map_err(|_| Error::Unsupported)?);
        } else {
            bytes.push(b);
        }
    }
    use std::os::unix::ffi::OsStringExt;
    Ok(std::ffi::OsString::from_vec(bytes).into())
}
fn mount_physical(path: &Path, id: Option<u64>, mounts: &[MountLocation]) -> Result<PathBuf> {
    let m = mounts
        .iter()
        .filter(|m| id.map_or_else(|| path.starts_with(&m.point), |id| id == m.mount_id))
        .max_by_key(|m| m.point.components().count())
        .ok_or(Error::Unsupported)?;
    Ok(m.root
        .join(crate::safe_file::strip_root(path, &m.point).map_err(|_| Error::PathUnresolvable)?))
}
fn mount_alias_overlap(
    a: &Directory,
    pa: &Path,
    ma: Option<u64>,
    b: &Directory,
    pb: &Path,
    mb: Option<u64>,
    mounts: &[MountLocation],
) -> Result<bool> {
    if a.device()? != b.device()? {
        return Ok(false);
    }
    let ap = mount_physical(pa, ma, mounts)?;
    let bp = mount_physical(pb, mb, mounts)?;
    let (ancestor, descendant, relative) = if let Ok(rel) = crate::safe_file::strip_root(&bp, &ap) {
        (a, b, rel)
    } else if let Ok(rel) = crate::safe_file::strip_root(&ap, &bp) {
        (b, a, rel)
    } else {
        return Ok(false);
    };
    let mut dir = ancestor.try_clone()?;
    for part in relative.components() {
        let std::path::Component::Normal(part) = part else {
            return Err(Error::PathUnresolvable);
        };
        dir = dir.open_dir(part.to_str().ok_or(Error::PathUnresolvable)?)?;
    }
    Ok(Identity::of(&dir)? == Identity::of(descendant)?)
}

impl FsContext {
    /// Verify the current handle ancestry, including protection and mount boundaries.
    pub(super) fn directory_chain(
        &self,
        root: usize,
        dir: &Directory,
        cycle: Option<Identity>,
    ) -> Result<()> {
        self.check_chain(root, dir, cycle, None)
    }
    fn check_chain(
        &self,
        root: usize,
        dir: &Directory,
        cycle: Option<Identity>,
        extras_parent: Option<Identity>,
    ) -> Result<()> {
        let r = &self.roots[root];
        let mut current = dir.try_clone()?;
        for depth in 0..1024 {
            let id = Identity::of(&current)?;
            if cycle == Some(id) {
                return Err(Error::Cycle);
            }
            if id.dev != r.identity.dev || different_mount(r.mount, current.mount_id()?) {
                return Err(Error::CrossDevice);
            }
            if id == Identity::of(&r.trash)?
                || self.protected.iter().any(|p| {
                    p.identity == id
                        && p.kind != Protection::CatalogBase
                        && !(p.kind == Protection::Upload
                            && depth == 1
                            && extras_parent == Some(id))
                })
            {
                return Err(Error::Protected);
            }
            if id == r.identity {
                return Ok(());
            }
            let next = current.parent_handle()?;
            if Identity::of(&next)? == id {
                return Err(Error::Changed);
            }
            current = next;
        }
        Err(Error::PathUnresolvable)
    }
    pub(super) fn directory_identity(&self, r: &Resolved) -> Result<Identity> {
        self.checked_identity(r, None)
    }
    pub(super) fn extras_identity(&self, r: &Resolved) -> Result<Identity> {
        self.checked_identity(r, Some(Identity::of(&r.parent)?))
    }
    fn checked_identity(&self, r: &Resolved, extras_parent: Option<Identity>) -> Result<Identity> {
        let dir = r.parent.open_dir(&r.name)?;
        let id = Identity::of(&dir)?;
        self.check_chain(r.root, &dir, None, extras_parent)?;
        if r.parent.entry_identity(&r.name)? != (id.dev, id.ino) {
            return Err(Error::Changed);
        }
        // Recompute protected ancestors: protected directories may have moved since startup.
        for p in &self.protected {
            if ancestor_ids(&p.handle)?.contains(&id) {
                return Err(Error::Protected);
            }
        }
        if self.roots.iter().any(|root| root.identity == id) {
            return Err(Error::Protected);
        }
        Ok(id)
    }
    pub(super) fn protects_catalog(&self, source: Identity, base: &str) -> Result<()> {
        let mut path = Path::new(base);
        let dir = loop {
            if let Some(root) = self.roots.iter().find(|r| r.path == path) {
                break root.handle.try_clone()?;
            }
            // Only external settings may be canonicalized. Inside a managed root,
            // retain NOFOLLOW, mount and protection checks, failing closed except
            // for missing components, whose nearest existing ancestor is protected.
            let opened = if self.roots.iter().any(|r| path.starts_with(&r.path)) {
                self.resolve(
                    &format!(
                        "{}/catalog-guard",
                        path.to_str().ok_or(Error::PathUnresolvable)?
                    ),
                    Access::Source,
                )
                .map(|child| child.parent)
            } else {
                std::fs::canonicalize(path)
                    .and_then(|canonical| Directory::open(&canonical))
                    .map_err(Error::from)
            };
            match opened {
                Ok(dir) => break dir,
                Err(Error::NotFound) => {
                    path = path.parent().ok_or(Error::PathUnresolvable)?;
                }
                Err(e) => return Err(e),
            }
        };
        if ancestor_ids(&dir)?.contains(&source) {
            return Err(Error::Protected);
        }
        Ok(())
    }
}

#[cfg(test)]
mod removal_mount_tests {
    use super::*;

    #[test]
    fn a2fix_db_removal_ignores_cross_device_observation() {
        struct Ledger;
        impl UploadLedger for Ledger {
            fn detach(&mut self, _: &[i64]) -> Result<()> {
                Ok(())
            }
            fn reset_imported(&mut self, _: &[i64]) -> Result<()> {
                Ok(())
            }
        }
        let dir = crate::unique_test_dir("removal_mount");
        std::fs::create_dir_all(dir.join("root/A/child")).unwrap();
        std::fs::create_dir(dir.join("journal")).unwrap();
        let mut context = FsContext::new(&[dir.join("root")], &[]).unwrap();
        // Exercise the real mount comparison without requiring mount privileges.
        context.roots[0].mount = Some(u64::MAX);
        let db = crate::db::connect_in_memory().unwrap();
        let a = crate::db::insert_folder_with_parent(
            &db,
            "A",
            None,
            dir.join("root/A").to_str().unwrap(),
        )
        .unwrap();
        crate::db::insert_folder_with_parent(
            &db,
            "child",
            Some(a),
            dir.join("root/A/child").to_str().unwrap(),
        )
        .unwrap();
        let mut ops = FileOps::new(
            context,
            Journal::open(&dir.join("journal")).unwrap(),
            db,
            Ledger,
        );
        assert_eq!(ops.remove_folder_from_catalog(a).unwrap().folder_count, 2);
        assert!(dir.join("root/A/child").is_dir());
        assert!(ops.journal.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
