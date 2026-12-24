//! A portable project archive. Documents keep their native bytes and asset names.
use super::*;
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use tempfile::{NamedTempFile, TempDir};

const APPLICATION_ID: i32 = 0x5343414d; // SCAM
const VERSION: i32 = 1;

#[derive(Debug)]
pub(super) struct Database {
    // Existing image/font tools consume real paths throughout the editing session.
    _workspace: TempDir,
    pub path: PathBuf,
    revision: Vec<u8>,
}

fn key(path: &Path) -> Result<String> {
    let name = path_text(path)?.replace('\\', "/");
    ensure!(
        normal_relative(&name)? == path,
        "invalid archive path: {name}"
    );
    Ok(name)
}

fn connect(path: &Path, flags: OpenFlags) -> Result<Connection> {
    let conn = Connection::open_with_flags(path, flags)?;
    conn.pragma_update(None, "trusted_schema", false)?;
    Ok(conn)
}

fn metadata(conn: &Connection) -> Result<(String, Vec<u8>)> {
    let app: i32 = conn.pragma_query_value(None, "application_id", |row| row.get(0))?;
    let version: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    ensure!(
        app == APPLICATION_ID,
        "not a Sportcam Builder SQLite project"
    );
    ensure!(
        version == VERSION,
        "unsupported SQLite project version {version}"
    );
    Ok(conn.query_row(
        "SELECT manifest, revision FROM project WHERE id=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

pub(super) fn open(path: &Path) -> Result<Project> {
    let path = path.canonicalize()?;
    let mut conn = connect(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = conn.transaction()?;
    let (manifest, revision) = metadata(&tx)?;
    let file = normal_relative(&manifest)?;
    ensure!(
        file.components().count() == 1 && extension_is(&file, "lvglp"),
        "invalid SQLite manifest filename"
    );
    let workspace = tempfile::tempdir()?;
    let root = workspace.path().canonicalize()?;
    {
        let mut stmt = tx.prepare("SELECT path, data FROM files ORDER BY path")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let out = resolve(&root, &name)?;
            ensure!(
                key(out.strip_prefix(&root)?)? == name,
                "ambiguous archive path: {name}"
            );
            fs::create_dir_all(out.parent().context("missing resource directory")?)?;
            File::create_new(out)?.write_all(row.get_ref(1)?.as_blob()?)?;
        }
    }
    tx.commit()?;
    let mut project = Project::open(&root.join(file))?;
    validate_assets(&project, &project.manifest)?;
    project.manifest_path = path.clone();
    project.database = Some(Database {
        _workspace: workspace,
        path,
        revision,
    });
    Ok(project)
}

pub(super) fn validate_assets(project: &Project, manifest: &Value) -> Result<()> {
    for name in asset_names(manifest)? {
        ensure!(
            external_asset(name)?.is_none(),
            "external resource in SQLite project: {name}"
        );
        project.resource_path(name)?;
    }
    Ok(())
}

fn insert_tree(conn: &Connection, root: &Path, dir: &Path) -> Result<()> {
    let mut insert = conn.prepare_cached("INSERT INTO files(path,data) VALUES(?1,?2)")?;
    for entry in fs::read_dir(dir)? {
        let file = entry?.path();
        let ty = file_type(&file)?;
        if ty.is_dir() {
            insert_tree(conn, root, &file)?;
        } else {
            ensure!(
                ty.is_file(),
                "unsupported archive entry: {}",
                file.display()
            );
            insert.execute(params![key(file.strip_prefix(root)?)?, fs::read(file)?])?;
        }
    }
    Ok(())
}

/// Create the database next to its destination and publish only after closing it.
pub(super) fn publish(
    path: &Path,
    project: &Project,
    workspace: TempDir,
    overwrite: bool,
) -> Result<Database> {
    validate_assets(project, &project.manifest)?;
    let temp = NamedTempFile::new_in(path.parent().context("missing database directory")?)?;
    let mut conn = connect(temp.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let tx = conn.transaction()?;
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", VERSION)?;
    tx.execute_batch("CREATE TABLE project(id INTEGER PRIMARY KEY CHECK(id=1), manifest TEXT NOT NULL, revision BLOB NOT NULL);
        CREATE TABLE files(path TEXT PRIMARY KEY COLLATE NOCASE, data BLOB NOT NULL) WITHOUT ROWID;")?;
    tx.execute(
        "INSERT INTO project VALUES(1,?1,randomblob(16))",
        [key(&project.manifest_file)?],
    )?;
    insert_tree(&tx, &project.root, &project.root)?;
    // Also detect edits made with external SQLite tools, including replacing an asset.
    for event in ["INSERT", "UPDATE", "DELETE"] {
        tx.execute_batch(&format!(
            "CREATE TRIGGER files_{event} AFTER {event} ON files BEGIN
            UPDATE project SET revision=randomblob(16) WHERE id=1; END;"
        ))?;
    }
    let (_, revision) = metadata(&tx)?;
    tx.commit()?;
    if overwrite && entry_exists(path)? {
        ensure!(
            file_type(path)?.is_file(),
            "expected a regular project file: {}",
            path.display()
        );
        // Replace a live database via SQLite, respecting its locks, WAL and readers.
        let is_database = {
            let mut reader = BufReader::new(File::open(path)?);
            let header = reader.fill_buf()?;
            header.is_empty() || header.starts_with(b"SQLite format 3\0")
        };
        if is_database {
            conn.backup(rusqlite::MAIN_DB, path, None)
                .with_context(|| format!("overwrite SQLite project {}", path.display()))?;
        } else {
            drop(conn);
            temp.persist(path).context("replace project file")?;
        }
    } else {
        drop(conn);
        temp.persist_noclobber(path)
            .context("create SQLite project")?;
    }
    Ok(Database {
        _workspace: workspace,
        path: path.into(),
        revision,
    })
}

impl Database {
    pub(super) fn check_revision(&self, conn: &Connection) -> Result<()> {
        ensure!(
            metadata(conn)?.1 == self.revision,
            "SQLite project changed since opening: {}",
            self.path.display()
        );
        Ok(())
    }

    pub(super) fn check_source(&self) -> Result<()> {
        self.check_revision(&connect(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)?)
    }

    pub(super) fn save(&mut self, root: &Path, writes: Vec<Pending>) -> Result<()> {
        let mut conn = connect(&self.path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check_revision(&tx)?;
        for item in &writes {
            let path = key(item.target.strip_prefix(root)?)?;
            if let Some(temp) = &item.temp {
                tx.execute(
                    "INSERT INTO files(path,data) VALUES(?1,?2)
                    ON CONFLICT(path) DO UPDATE SET data=excluded.data",
                    params![path, fs::read(temp)?],
                )?;
            } else {
                ensure!(
                    tx.execute("DELETE FROM files WHERE path=?1", [path])? == 1,
                    "Missing page in SQLite project"
                );
            }
        }
        let (_, revision) = metadata(&tx)?;
        // A failed database commit rolls back the private working files as well.
        commit(writes, || Ok(tx.commit()?))?;
        self.revision = revision;
        Ok(())
    }
}
