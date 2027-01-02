use std::{
    cmp::Ordering,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tempfile::NamedTempFile;
use zip::ZipArchive;

use crate::process;

pub const REPO: &str = env!("WHISKEY_UPDATE_REPO");
pub const ASSET_NAME: &str = "neat-win64.zip";
pub const CHECKSUMS_NAME: &str = "SHA256SUMS.txt";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const MAX_RELEASE_ZIP: u64 = 256 * 1024 * 1024;
const MAX_RELEASE_MEMBER: u64 = 128 * 1024 * 1024;
const MAX_CHECKSUMS_BYTES: u64 = 64 * 1024;
const MAX_RELEASES_API_BYTES: u64 = 2 * 1024 * 1024;

/// A versioned release available for update or rollback (adapted from Tequila v1.0.0, GPL-3.0-or-later).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseEntry {
    pub tag: String,
    pub version: String,
    pub name: String,
    pub published_at: String,
    pub prerelease: bool,
    pub asset_url: String,
    pub asset_size: u64,
    pub checksums_url: String,
    pub is_current: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    /// The release that is installed is offered again, for it is not whole ([`native_missing`]).
    pub repair: bool,
    pub release_name: String,
    pub release_url: String,
    pub notes: String,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksums_url: Option<String>,
    pub source: String,
    #[serde(skip)]
    signed_digest: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub stage: String,
    pub message: String,
    pub bytes: u64,
    pub total: Option<u64>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: String,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let (core, pre) = match stripped.split_once('-') {
        Some((c, p)) => (c, p.to_owned()),
        None => (stripped, String::new()),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

fn parse_checksum(contents: &str, filename: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next().unwrap_or("").trim_start_matches('*');
        if hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && (name.eq_ignore_ascii_case(filename)
                || Path::new(name)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(filename)))
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

// Verify the release manifest before showing or installing a new version.
// Always requires a valid SHA-256 entry for `ASSET_NAME` fetched over pinned
// GitHub HTTPS (`release_asset`). When an optional `# RSA-SHA256 ` publisher
// signature is present, verifies it strictly against `update-public.der` and
// binds the repository and tag to the digest.
fn verified_digest(text: &str, repo: &str, version: &str) -> Result<String> {
    if let Some((manifest, hex)) = text.rsplit_once("# RSA-SHA256 ") {
        use ring::signature::{RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};
        let hex = hex.trim_end();
        ensure!(hex.len() == 768 && hex.is_ascii(), "Invalid signature format");
        let signature = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()?;
        let public_key = include_bytes!("../update-public.der");
        UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, public_key.as_slice())
            .verify(manifest.as_bytes(), &signature)
            .map_err(|_| anyhow!("NEAT publisher signature verification failed"))?;
        ensure!(
            manifest.starts_with(&format!("# NEAT {repo} v{version}\n"))
                || manifest.starts_with(&format!("# Whiskey {repo} v{version}\n")),
            "Release source or version does not match the signed manifest"
        );
        return parse_checksum(manifest, ASSET_NAME).context("Missing signed NEAT ZIP checksum");
    }
    parse_checksum(text, ASSET_NAME).context("Missing NEAT ZIP checksum in SHA256SUMS.txt")
}

fn signed_checksum(client: &Client, url: &str, version: &str) -> Result<String> {
    let response = client.get(url).send()?.error_for_status()?;
    if response
        .content_length()
        .is_some_and(|len| len > MAX_CHECKSUMS_BYTES)
    {
        bail!("Release manifest exceeds size limit");
    }
    let mut body = String::new();
    response
        .take(MAX_CHECKSUMS_BYTES + 1)
        .read_to_string(&mut body)?;
    ensure!(
        body.len() as u64 <= MAX_CHECKSUMS_BYTES,
        "Release manifest too large"
    );
    verified_digest(&body, REPO, version)
}

fn valid_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 64
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+_".contains(&b))
        && !tag.contains("..")
}

/// Verifies `url` is a canonical HTTPS GitHub release download URL for the pinned `repo`, `tag`, and `name`.
fn release_asset(repo: &str, tag: &str, name: &str, url: &str) -> bool {
    if repo.is_empty() || !valid_tag(tag) {
        return false;
    }
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("github.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return false;
    }
    // `url::Url::parse` normalizes away default `:443`, dot segments, and empty `?`/`#` suffixes;
    // require the raw URL itself to match the canonical `https://github.com/...` form.
    let expected = format!("https://github.com/{repo}/releases/download/{tag}/{name}");
    url.starts_with("https://github.com/")
        && url.eq_ignore_ascii_case(&expected)
        && parsed.as_str().eq_ignore_ascii_case(&expected)
}

fn http_client(timeout: Duration) -> Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() < 5 && url.scheme() == "https"
                && matches!(url.host_str(), Some("github.com" | "objects.githubusercontent.com"
                    | "release-assets.githubusercontent.com" | "api.github.com"))
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .connect_timeout(Duration::from_secs(15))
        .timeout(timeout)
        .user_agent(format!("NEAT-Launcher/{CURRENT_VERSION}"))
        .build()
        .context("Creating HTTP client for updater")
}

/// Remove any `.old` / `.new` launcher artifact left behind by a previous self-update.
pub fn cleanup_old_launcher() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = append_suffix(&exe, ".old");
    if old.is_file() {
        let _ = fs::remove_file(&old);
    }
    let staged = append_suffix(&exe, ".new");
    if staged.is_file() {
        let _ = fs::remove_file(&staged);
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// The launcher of this version knows of no folder `native`, and leaves it out when it installs a newer release.
const LAST_WITHOUT_NATIVE: &str = "0.2.0";

/// Whether this launcher is an installed one whose native program is missing or not whole: the update that brought the launcher left it out, or an
/// antivirus took it away. Play would start the older layer.
pub fn native_missing() -> bool {
    std::env::current_exe().is_ok_and(|exe| lacks_native(&exe))
}

fn lacks_native(launcher: &Path) -> bool {
    launcher.file_name().is_some_and(|name| name.eq_ignore_ascii_case("neat-launcher.exe"))
        && launcher.parent().is_some_and(|root| root.join("neat.exe").is_file() && !crate::native::present(root))
}

/// Only the fork selected at build time can supply an update.
pub fn check() -> Result<UpdateInfo> {
    ensure!(!REPO.is_empty(), "This build has no NEAT update repository configured.");
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let client = http_client(Duration::from_secs(20))?;
    let request = client.get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    let name = "GitHub";
    let response = request
        .send()
        .with_context(|| format!("Checking {name} for NEAT updates"))?;
    // A fork with no release yet: nothing to update to.
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateInfo {
            signed_digest: None,
            current_version: CURRENT_VERSION.to_owned(),
            latest_version: CURRENT_VERSION.to_owned(),
            update_available: false,
            repair: false,
            release_name: "No release yet".to_owned(),
            release_url: format!("https://github.com/{REPO}"),
            notes: String::new(),
            asset_url: None,
            asset_size: None,
            checksums_url: None,
            source: name.to_owned(),
        });
    }
    ensure!(
        response.status().is_success(),
        "{name} returned HTTP {}",
        response.status()
    );
    let mut body = String::new();
    response.take(2_097_153).read_to_string(&mut body)?;
    ensure!(body.len() <= 2_097_152, "Release metadata too large");
    let release: GitHubRelease = serde_json::from_str(&body)
        .with_context(|| format!("Parsing the {name} release metadata"))?;
    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(ASSET_NAME));
    let checksums = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(CHECKSUMS_NAME));
    let newer = is_newer(CURRENT_VERSION, &latest_version);
    let repair = !newer && latest_version == CURRENT_VERSION && is_newer(LAST_WITHOUT_NATIVE, &latest_version) && native_missing();
    let update_available = newer || repair;
    if update_available {
        for (file, entry) in [(ASSET_NAME, asset), (CHECKSUMS_NAME, checksums)] {
            ensure!(entry.is_some_and(|a| release_asset(REPO, &release.tag_name, file, &a.browser_download_url)),
                "Missing or invalid NEAT release file {file}");
        }
    }

    let signed_digest = if update_available {
        let sums = checksums.context("Missing release manifest")?;
        Some(signed_checksum(&client, &sums.browser_download_url, &latest_version)?)
    } else {
        None
    };
    Ok(UpdateInfo {
        signed_digest,
        current_version: CURRENT_VERSION.to_owned(),
        latest_version,
        update_available,
        repair,
        release_name: release.name.filter(|n| !n.is_empty()).unwrap_or(release.tag_name),
        release_url: if !release.html_url.starts_with(&format!("https://github.com/{REPO}/releases/")) {
            format!("https://github.com/{REPO}/releases/latest")
        } else {
            release.html_url
        },
        notes: release.body.unwrap_or_default(),
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        asset_size: asset.map(|a| a.size),
        checksums_url: checksums.map(|a| a.browser_download_url.clone()),
        source: name.to_owned(),
    })
}

fn emit_progress(app: &AppHandle, stage: &str, message: impl Into<String>, bytes: u64, total: Option<u64>) {
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: stage.to_owned(),
            message: message.into(),
            bytes,
            total,
        },
    );
}

fn download_verified_zip(
    app: &AppHandle,
    client: &Client,
    info: &UpdateInfo,
    dir: &Path,
) -> Result<NamedTempFile> {
    let asset_url = info
        .asset_url
        .as_deref()
        .context("Release is missing neat-win64.zip")?;

    let expected_hash = info.signed_digest.as_deref().context("Missing verified publisher digest")?;

    emit_progress(
        app,
        "downloading",
        format!("Downloading NEAT v{}...", info.latest_version),
        0,
        info.asset_size,
    );
    let mut response = client
        .get(asset_url)
        .send()
        .context("Downloading neat-win64.zip")?;
    ensure!(
        response.status().is_success(),
        "Update download returned HTTP {}",
        response.status()
    );
    let total = response.content_length().or(info.asset_size);
    if let Some(len) = total {
        ensure!(len <= MAX_RELEASE_ZIP, "Update archive exceeds size limit");
    }

    let mut temp = NamedTempFile::new_in(dir)
        .or_else(|_| NamedTempFile::new())
        .context("Creating temporary download file")?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();
    loop {
        let n = response
            .read(&mut buffer)
            .context("Reading update archive")?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        ensure!(
            downloaded <= MAX_RELEASE_ZIP,
            "Update archive exceeded size limit"
        );
        hasher.update(&buffer[..n]);
        temp.write_all(&buffer[..n])
            .context("Writing update archive")?;
        if last_emit.elapsed() >= Duration::from_millis(100) {
            emit_progress(
                app,
                "downloading",
                format!("Downloading NEAT v{}...", info.latest_version),
                downloaded,
                total,
            );
            last_emit = Instant::now();
        }
    }
    temp.flush().context("Flushing update archive")?;
    temp.as_file_mut().seek(SeekFrom::Start(0))?;

    emit_progress(
        app,
        "verifying",
        "Verifying SHA-256 checksumâ€¦",
        downloaded,
        total,
    );
    let actual_hash = format!("{:x}", hasher.finalize());
    ensure!(
        actual_hash.eq_ignore_ascii_case(expected_hash),
        "SHA-256 mismatch for {ASSET_NAME}: expected {expected_hash}, got {actual_hash}"
    );

    Ok(temp)
}

/// Relative path allowed to be extracted from a Whiskey release archive.
/// Never touches `data/`, `cache/`, runtime DLL folders, `launcher-config.json`, or game files.
fn allowed_release_entry(raw: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./");
    if trimmed.is_empty() || trimmed.ends_with('/') || trimmed.contains(':') {
        return None;
    }
    let path = Path::new(trimmed);
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) if !part.to_string_lossy().ends_with([' ', '.']) => clean.push(part),
            _ => return None,
        }
    }
    let mut iter = clean.components();
    let first = iter.next()?.as_os_str().to_str()?;
    let second = iter.next();
    match (first, second) {
        (
            "neat.exe" | "neat-launcher.exe" | "LICENSE" | "README.md"
            | "CHANGELOG.md",
            None,
        ) => Some(clean),
        ("scripts" | "licenses" | "shader-replace" | "native", Some(_)) => Some(clean),
        _ => None,
    }
}

fn write_atomic_file(dest: &Path, bytes: &[u8]) -> Result<()> {
    let parent = dest
        .parent()
        .context("Missing destination parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Creating folder {}", parent.display()))?;
    let mut temp = NamedTempFile::new_in(parent)
        .with_context(|| format!("Creating temp file in {}", parent.display()))?;
    temp.write_all(bytes)
        .with_context(|| format!("Writing {}", dest.display()))?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(dest)
        .map(|_| ())
        .map_err(|e| anyhow!("Replacing {}: {}", dest.display(), e.error))
}

/// Renames, and tries again for a while when somebody just looks into what is there (a virus scanner does with what is new).
pub(crate) fn rename_patiently(from: &Path, to: &Path) -> std::io::Result<()> {
    /// Windows' answers for that: access denied, a sharing violation, a lock violation.
    const HELD: [i32; 3] = [5, 32, 33];
    let began = Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(e) if e.raw_os_error().is_some_and(|code| HELD.contains(&code)) && began.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

// Keep the previous package until the new launcher actually starts.
// Publish the rollback directory with one rename, before the first live write.
const JOURNAL: &str = ".neat-rollback";
#[derive(Serialize, Deserialize)]
struct Journal {
    launcher_sha: String,
    // Backups use indices, never paths from the ZIP.
    files: Vec<(PathBuf, Option<String>)>,
}

fn install_lock(root: &Path) -> Result<File> {
    let file = File::options().read(true).write(true).create(true).truncate(false)
        .open(root.join(".neat-install.lock"))?;
    file.try_lock().context("Another NEAT installation is running")?;
    Ok(file)
}

fn plan_rollback(root: &Path, launcher: &[u8], paths: &[PathBuf]) -> Result<()> {
    let temp = tempfile::Builder::new().prefix(".neat-backup-").tempdir_in(root)?;
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for path in paths {
        ensure!(seen.insert(path.as_os_str().to_ascii_lowercase()), "Duplicate update destination");
        let dest = root.join(path);
        let original = if dest.try_exists()? {
            let bytes = fs::read(&dest)?;
            let mut copy = File::create(temp.path().join(files.len().to_string()))?;
            copy.write_all(&bytes)?;
            copy.sync_all()?;
            Some(format!("{:x}", Sha256::digest(&bytes)))
        } else {
            None
        };
        files.push((path.clone(), original));
    }
    let journal = Journal { launcher_sha: format!("{:x}", Sha256::digest(launcher)), files };
    let mut manifest = File::create(temp.path().join("index.json"))?;
    serde_json::to_writer(&mut manifest, &journal)?;
    manifest.sync_all()?;
    drop(manifest);
    fs::rename(temp.path(), root.join(JOURNAL))?;
    Ok(())
}

fn recover(root: &Path, launched: Option<&Path>) -> Result<()> {
    let dir = root.join(JOURNAL);
    if !dir.try_exists()? { return Ok(()); }
    let info: Journal = serde_json::from_slice(&fs::read(dir.join("index.json"))?)?;
    let committed = match launched {
        Some(exe) => dir.join("complete").is_file() && format!("{:x}", Sha256::digest(fs::read(exe)?)) == info.launcher_sha,
        None => false,
    };
    if !committed {
        for (i, (path, old)) in info.files.iter().enumerate().rev() {
            let checked = allowed_release_entry(path.to_str().context("Invalid update path")?);
            ensure!(checked.as_ref() == Some(path) && path != Path::new("neat-launcher.exe"),
                "Unexpected rollback destination");
            let dest = root.join(path);
            if let Some(expected) = old {
                let is_it = |file: &Path| fs::read(file).is_ok_and(|bytes| &format!("{:x}", Sha256::digest(bytes)) == expected);
                if is_it(&dest) {
                    continue; // Never replaced, or put back by a try that was cut short.
                }
                let backup = dir.join(i.to_string());
                ensure!(is_it(&backup), "Damaged update backup of {}", path.display());
                // Moved, not copied: the disk may be full, which is how most updates fail.
                fs::create_dir_all(dest.parent().context("Missing destination parent directory")?)?;
                rename_patiently(&backup, &dest).with_context(|| format!("Putting back {}", dest.display()))?;
            } else if dest.try_exists()? {
                fs::remove_file(dest)?;
            }
        }
    }
    // A second interruption during cleanup can only leave an inert temp dir.
    let retired = tempfile::Builder::new().prefix(".neat-done-").tempdir_in(root)?;
    rename_patiently(&dir, &retired.path().join("completed"))?;
    Ok(())
}

/// Puts the version before back after an update that was cut short, or lets go of its copy after one that was not. While this fails NEAT's files may be
/// of two versions: nothing may be started or installed.
pub fn recover_installation() -> Result<()> {
    let exe = std::env::current_exe()?;
    let root = exe.parent().context("Missing install directory")?;
    if root.join(JOURNAL).try_exists()? {
        let _lock = install_lock(root)?;
        recover(root, Some(&exe)).context("Restoring an interrupted NEAT update")?;
    }
    Ok(())
}
fn self_replace_executable(current_exe: &Path, new_bytes: &[u8]) -> Result<()> {
    let parent = current_exe
        .parent()
        .context("Current launcher path has no parent directory")?;
    let staged = append_suffix(current_exe, ".new");
    let backup = append_suffix(current_exe, ".old");

    {
        let mut f = File::create(&staged)
            .with_context(|| format!("Staging {}", staged.display()))?;
        f.write_all(new_bytes)
            .with_context(|| format!("Writing {}", staged.display()))?;
        f.sync_all()?;
    }

    if backup.exists() {
        let _ = fs::remove_file(&backup);
    }

    // Windows allows renaming a running executable on the same volume.
    fs::rename(current_exe, &backup).with_context(|| {
        format!(
            "Backing up running launcher in {} before replacement",
            parent.display()
        )
    })?;

    if let Err(err) = fs::rename(&staged, current_exe) {
        let _ = fs::rename(&backup, current_exe);
        let _ = fs::remove_file(&staged);
        return Err(err).with_context(|| format!("Installing updated {}", current_exe.display()));
    }

    Ok(())
}

/// Extract validated payload entries from `archive_file` into `install_dir`.
/// Returns the new `neat-launcher.exe` bytes separately so the caller can perform
/// self-replacement only after every non-launcher file (including `neat.exe`) succeeds.
fn apply_archive(archive_file: File, install_dir: &Path) -> Result<Vec<u8>> {
    ensure!(!install_dir.join(JOURNAL).try_exists()?, "Restart NEAT to recover the previous update");
    let mut archive = ZipArchive::new(archive_file).context("Opening downloaded ZIP archive")?;
    let mut entries: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut remaining = 512 * 1024 * 1024u64;
    let mut launcher_bytes: Option<Vec<u8>> = None;
    let mut installed_neat_exe = false;

    for i in 0..archive.len() {
        let mut member = archive.by_index(i).context("Reading ZIP entry")?;
        if member.is_dir() {
            continue;
        }
        let Some(rel) = allowed_release_entry(&member.name().context("Reading a ZIP entry's name")?) else {
            continue;
        };
        ensure!(
            member.size() <= MAX_RELEASE_MEMBER.min(remaining),
            "Archive member {} exceeds size limit",
            rel.display()
        );
        let mut bytes = Vec::with_capacity(member.size().min(MAX_RELEASE_MEMBER) as usize);
        member
            .by_ref()
            .take(MAX_RELEASE_MEMBER + 1)
            .read_to_end(&mut bytes)
            .with_context(|| format!("Extracting {}", rel.display()))?;
        ensure!(
            bytes.len() as u64 <= MAX_RELEASE_MEMBER,
            "Archive member {} exceeded size limit",
            rel.display()
        );
        remaining = remaining.checked_sub(bytes.len() as u64)
            .context("NEAT archive exceeds the unpacked size limit")?;
        if rel == Path::new("neat-launcher.exe") {
            ensure!(launcher_bytes.is_none(), "Duplicate NEAT launcher");
            launcher_bytes = Some(bytes);
        } else {
            if rel == Path::new("neat.exe") {
                ensure!(!installed_neat_exe && !bytes.is_empty(), "Invalid NEAT core");
                installed_neat_exe = true;
            }
            entries.push((rel, bytes));
        }
    }

    let launcher = launcher_bytes.filter(|bytes| !bytes.is_empty())
        .context("NEAT release is missing the launcher")?;
    ensure!(installed_neat_exe, "NEAT release is missing the core");

    // Replace neat.exe first so if an external game process holds a lock we abort cleanly
    // before touching shader-replace/ or the launcher executable.
    entries.sort_by_key(|(rel, _)| if rel == Path::new("neat.exe") { 0 } else { 1 });

    // Track shipped shader-replace/ files so retired .dxil/.views files left over from
    // older releases are pruned once the new release is written.
    let mut new_shader_files = std::collections::HashSet::new();
    let mut destinations = Vec::new();
    for (rel, _) in &entries {
        destinations.push(rel.clone());
        if let Ok(inner) = rel.strip_prefix("shader-replace") {
            new_shader_files.insert(inner.as_os_str().to_ascii_lowercase());
        }
    }
    let retained = destinations.len();
    if !new_shader_files.is_empty() {
        collect_retired_shaders(install_dir, Path::new(""), &new_shader_files, &mut destinations)?;
    }
    // The native program's shader pack is made with every file that lies there: what this release does not have any more has to go.
    let native_shaders = Path::new("native").join("shader-replace");
    let incoming: std::collections::HashSet<_> =
        entries.iter().filter(|(rel, _)| rel.starts_with(&native_shaders)).map(|(rel, _)| rel.as_os_str().to_ascii_lowercase()).collect();
    if !incoming.is_empty() {
        collect_left_over(install_dir, &native_shaders, &incoming, &mut destinations)?;
    }

    plan_rollback(install_dir, &launcher, &destinations)?;
    for (rel, bytes) in entries {
        write_atomic_file(&install_dir.join(rel), &bytes)?;
    }
    for rel in &destinations[retained..] {
        fs::remove_file(install_dir.join(rel))?;
    }
    File::create(install_dir.join(JOURNAL).join("complete"))?.sync_all()?;
    Ok(launcher)
}

/// All files in `folder` of the installation and below it that are not `incoming`. (Links are left alone: what they lead to is not ours.)
fn collect_left_over(
    root: &Path,
    folder: &Path,
    incoming: &std::collections::HashSet<std::ffi::OsString>,
    destinations: &mut Vec<PathBuf>,
) -> Result<()> {
    let there = match fs::read_dir(root.join(folder)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        there => there?,
    };
    for entry in there {
        let entry = entry?;
        let rel = folder.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_left_over(root, &rel, incoming, destinations)?;
        } else if kind.is_file()
            && !incoming.contains(&rel.as_os_str().to_ascii_lowercase())
            // (Any other name the recovery would refuse.)
            && rel.to_str().and_then(allowed_release_entry).as_ref() == Some(&rel)
        {
            destinations.push(rel);
        }
    }
    Ok(())
}

/// Walk `shader-replace/` (and its packaged `nvidia-od/` subtree) to prune
/// retired shipped shaders through the rollback journal, refusing symlinks
/// and junctions (`FILE_ATTRIBUTE_REPARSE_POINT`).
fn collect_retired_shaders(
    root: &Path,
    relative: &Path,
    incoming: &std::collections::HashSet<std::ffi::OsString>,
    destinations: &mut Vec<PathBuf>,
) -> Result<()> {
    let dir = root.join("shader-replace").join(relative);
    let metadata = match fs::symlink_metadata(&dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            metadata.file_attributes() & 0x400 == 0,
            "Linked shader directory {}",
            dir.display()
        );
    }
    ensure!(
        metadata.is_dir(),
        "Invalid shader directory {}",
        dir.display()
    );
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let rel = relative.join(&name);
        let kind = entry.file_type()?;
        if (relative.as_os_str().is_empty() && name.eq_ignore_ascii_case("nvidia-od"))
            || (!relative.as_os_str().is_empty() && (kind.is_dir() || kind.is_symlink()))
        {
            collect_retired_shaders(root, &rel, incoming, destinations)?;
        } else if kind.is_file() {
            let lower = name.to_string_lossy().to_ascii_lowercase();
            let shipped = if relative.as_os_str().is_empty() {
                crate::pcsetup::SHIPPED_SHADERS
                    .binary_search(&lower.as_str())
                    .is_ok()
            } else {
                // Inside `nvidia-od/`, prune retired packaged shader files without touching non-shader files.
                matches!(
                    Path::new(&lower).extension().and_then(|e| e.to_str()),
                    Some(
                        "dxil"
                            | "views"
                            | "interface"
                            | "cbvs"
                            | "srvs"
                            | "tsrvs"
                            | "tuavs"
                            | "uavs"
                            | "samplers"
                            | "roots"
                            | "bindings"
                            | "meta"
                            | "manifest"
                            | "json"
                            | "toml"
                            | "txt"
                            | "cfg"
                    )
                ) || lower == ".shader-pack-version"
            };
            if shipped && !incoming.contains(&rel.as_os_str().to_ascii_lowercase()) {
                destinations.push(Path::new("shader-replace").join(rel));
            }
        }
    }
    Ok(())
}

fn filter_releases(repo: &str, releases: Vec<GitHubRelease>, current: &str) -> Vec<ReleaseEntry> {
    let mut entries: Vec<ReleaseEntry> = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let asset = r
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(ASSET_NAME))?;
            let checksums = r
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(CHECKSUMS_NAME))?;
            if !release_asset(repo, &r.tag_name, ASSET_NAME, &asset.browser_download_url)
                || !release_asset(
                    repo,
                    &r.tag_name,
                    CHECKSUMS_NAME,
                    &checksums.browser_download_url,
                )
            {
                return None;
            }
            let version = r
                .tag_name
                .trim()
                .trim_start_matches(['v', 'V'])
                .to_owned();
            let is_current = match (parse_semver(current), parse_semver(&version)) {
                (Some(a), Some(b)) => a == b,
                _ => current.eq_ignore_ascii_case(&version),
            };
            Some(ReleaseEntry {
                name: r
                    .name
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| r.tag_name.clone()),
                tag: r.tag_name,
                version,
                published_at: r.published_at,
                prerelease: r.prerelease,
                asset_url: asset.browser_download_url.clone(),
                asset_size: asset.size,
                checksums_url: checksums.browser_download_url.clone(),
                is_current,
            })
        })
        .collect();
    entries.sort_by(|a, b| {
        parse_semver(&b.version)
            .cmp(&parse_semver(&a.version))
            .then_with(|| b.published_at.cmp(&a.published_at))
    });
    entries
}

/// Lists recent GitHub Releases of NEAT's pinned `REPO` that include both `neat-win64.zip` and `SHA256SUMS.txt`.
pub fn list_releases() -> Result<Vec<ReleaseEntry>> {
    ensure!(
        !REPO.is_empty(),
        "This build has no NEAT update repository configured."
    );
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=20");
    let client = http_client(Duration::from_secs(20))?;
    let response = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .context("Fetching NEAT releases from GitHub")?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(Vec::new());
    }
    if !status.is_success() {
        if matches!(
            status,
            reqwest::StatusCode::FORBIDDEN | reqwest::StatusCode::TOO_MANY_REQUESTS
        ) || response
            .headers()
            .get("x-ratelimit-remaining")
            .is_some_and(|v| v == "0")
        {
            bail!("GitHub API rate limit reached (HTTP {status}) — try again in a few minutes");
        }
        bail!("GitHub returned HTTP {status}");
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_RELEASES_API_BYTES)
    {
        bail!("GitHub release list exceeded size limit");
    }
    let mut body = Vec::new();
    response
        .take(MAX_RELEASES_API_BYTES + 1)
        .read_to_end(&mut body)
        .context("Reading GitHub release list")?;
    ensure!(
        body.len() as u64 <= MAX_RELEASES_API_BYTES,
        "GitHub release list exceeded size limit"
    );
    let releases: Vec<GitHubRelease> =
        serde_json::from_slice(&body).context("Parsing GitHub release list")?;
    Ok(filter_releases(REPO, releases, CURRENT_VERSION))
}

fn validate_release_request(
    repo: &str,
    tag: &str,
    asset_url: &str,
    checksums_url: &str,
) -> Result<String> {
    let tag = tag.trim();
    ensure!(!repo.is_empty(), "No NEAT update repository configured");
    ensure!(valid_tag(tag), "Invalid release tag");
    ensure!(
        release_asset(repo, tag, ASSET_NAME, asset_url)
            && release_asset(repo, tag, CHECKSUMS_NAME, checksums_url),
        "Refusing release download outside the pinned NEAT repository or with mismatched tag/checksums URLs"
    );
    Ok(tag.trim_start_matches(['v', 'V']).to_owned())
}

fn apply_and_restart(app: &AppHandle, core_exe: &Path, info: UpdateInfo) -> Result<UpdateInfo> {
    let current_exe = std::env::current_exe().context("Locating current launcher executable")?;
    let install_dir = current_exe.parent().context("Missing NEAT install directory")?;
    let local_core = install_dir.join("neat.exe");
    ensure!(
        current_exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("neat-launcher.exe"))
            && local_core.is_file()
            && (core_exe.as_os_str().is_empty()
                || core_exe.canonicalize()? == local_core.canonicalize()?),
        "Keep neat-launcher.exe beside neat.exe and select that copy before updating."
    );

    let client = http_client(Duration::from_secs(300))?;
    let temp = download_verified_zip(app, &client, &info, install_dir)?;

    emit_progress(
        app,
        "installing",
        format!("Installing NEAT v{}...", info.latest_version),
        0,
        None,
    );
    let archive_file = temp.reopen().context("Reopening downloaded update archive")?;
    let lock = install_lock(install_dir)?;
    ensure!(
        !install_dir.join(JOURNAL).try_exists()?,
        "Restart to finish the previous update"
    );
    let apply = apply_archive(archive_file, install_dir)
        .and_then(|launcher| self_replace_executable(&current_exe, &launcher));
    if let Err(error) = apply {
        recover(install_dir, None).context("Update failed and recovery needs a restart")?;
        return Err(error);
    }
    drop(temp);
    drop(lock);

    emit_progress(
        app,
        "restarting",
        format!("Switched to v{} — restarting NEAT...", info.latest_version),
        0,
        None,
    );

    process::command(&current_exe)
        .spawn()
        .with_context(|| format!("Relaunching {}", current_exe.display()))?;
    app.exit(0);
    Ok(info)
}

/// Download, SHA-256 verify, extract, self-replace, and relaunch NEAT from the latest GitHub Release.
pub fn install_and_restart(app: &AppHandle, core_exe: &Path) -> Result<UpdateInfo> {
    let info = check()?;
    if !info.update_available {
        bail!("NEAT v{} is already up to date", info.current_version);
    }
    apply_and_restart(app, core_exe, info)
}

/// Download, SHA-256 verify, extract, and switch NEAT to a specific pinned GitHub Release tag (upgrade, repair, or rollback).
pub fn install_release(
    app: &AppHandle,
    core_exe: &Path,
    tag: String,
    asset_url: String,
    checksums_url: String,
) -> Result<UpdateInfo> {
    let version = validate_release_request(REPO, &tag, &asset_url, &checksums_url)?;
    let client = http_client(Duration::from_secs(30))?;
    let digest = signed_checksum(&client, &checksums_url, &version)?;
    let info = UpdateInfo {
        current_version: CURRENT_VERSION.to_owned(),
        latest_version: version,
        update_available: true,
        repair: false,
        release_name: tag.clone(),
        release_url: format!("https://github.com/{REPO}/releases/tag/{tag}"),
        notes: String::new(),
        asset_url: Some(asset_url),
        asset_size: None,
        checksums_url: Some(checksums_url),
        source: "GitHub".to_owned(),
        signed_digest: Some(digest),
    };
    apply_and_restart(app, core_exe, info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    // Offline release check. Opt in against the actual signed distribution.
    #[test]
    #[ignore = "requires packaged release assets"]
    fn signed_distribution() {
        let root = PathBuf::from(std::env::var_os("WHISKEY_TEST_ASSETS").unwrap());
        let manifest = fs::read_to_string(root.join(CHECKSUMS_NAME)).unwrap();
        let digest = verified_digest(&manifest, REPO, CURRENT_VERSION).unwrap();
        let bytes = fs::read(root.join(ASSET_NAME)).unwrap();
        assert_eq!(digest, format!("{:x}", Sha256::digest(&bytes)));
        assert!(verified_digest(&manifest, REPO, "0.0.0").is_err());
        assert!(verified_digest(&manifest, "other/project", CURRENT_VERSION).is_err());
        let altered = manifest.replace("neat-source.zip", "different.zip");
        assert!(verified_digest(&altered, REPO, CURRENT_VERSION).is_err());
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("launcher-config.json"), "keep").unwrap();
        let launcher = apply_archive(File::open(root.join(ASSET_NAME)).unwrap(), dir.path()).unwrap();
        assert!(launcher.starts_with(b"MZ"));
        assert_eq!(fs::read_to_string(dir.path().join("launcher-config.json")).unwrap(), "keep");
        assert!(dir.path().join("neat.exe").is_file());
    }

    #[test]
    fn semver_ordering_handles_v_prefix_and_prereleases() {
        assert!(is_newer("0.1.1", "0.2.0"));
        assert!(is_newer("0.1.1", "v0.2.0"));
        assert!(is_newer("0.2.9", "0.2.10"));
        assert!(is_newer("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.1.9"));
        assert!(!is_newer("0.2.0", "0.2.0-rc.1"));
        assert!(!is_newer("0.2.0", "not-a-version"));
    }

    // Run the exact updater replacement/launch path in a disposable directory.
    // A child running from the installed name replaces its own mapped image,
    // then launches the new one to process the committed journal.
    #[test]
    #[cfg(windows)]
    fn live_self_replace_and_relaunch() {
        const NAME: &str = "updater::tests::live_self_replace_and_relaunch";
        let exe = std::env::current_exe().unwrap();
        if exe.file_name().is_some_and(|n| n == "neat-launcher.exe")
            && exe.parent().unwrap().file_name().is_some_and(|n| n.to_string_lossy().starts_with("neat-test-"))
        {
            let root = exe.parent().unwrap();
            if root.join(JOURNAL).exists() {
                recover_installation().unwrap();
                assert!(!root.join(JOURNAL).exists());
                assert_eq!(fs::read(root.join("neat.exe")).unwrap(), b"new core");
                fs::write(root.join("restarted"), b"ok").unwrap();
                return;
            }
            let mut bytes = fs::read(&exe).unwrap();
            // Harmless PE overlay distinguishes the two process images.
            bytes.extend_from_slice(b"NEAT test fixture");
            let lock = install_lock(root).unwrap();
            plan_rollback(root, &bytes, &[PathBuf::from("neat.exe")]).unwrap();
            write_atomic_file(&root.join("neat.exe"), b"new core").unwrap();
            fs::write(root.join(JOURNAL).join("complete"), b"").unwrap();
            self_replace_executable(&exe, &bytes).unwrap();
            drop(lock);
            assert!(process::command(&exe).args(["--exact", NAME]).status().unwrap().success());
            return;
        }
        let temp = tempfile::Builder::new().prefix("neat-test-").tempdir().unwrap();
        let target = temp.path().join("neat-launcher.exe");
        fs::copy(exe, &target).unwrap();
        fs::write(temp.path().join("neat.exe"), b"old core").unwrap();
        assert!(process::command(&target).args(["--exact", NAME]).status().unwrap().success());
        assert_eq!(fs::read(temp.path().join("restarted")).unwrap(), b"ok");
        assert!(append_suffix(&target, ".old").is_file());
    }

    #[test]
    fn recovery_is_repeatable_and_keeps_the_active_release_coherent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let core = root.join("neat.exe");
        let launcher = root.join("neat-launcher.exe");
        let added = root.join("README.md");
        fs::write(&core, b"original").unwrap();
        fs::write(&launcher, b"old launcher").unwrap();
        let paths = vec![PathBuf::from("neat.exe"), PathBuf::from("README.md")];
        plan_rollback(root, b"next", &paths).unwrap();
        fs::write(&core, b"incomplete").unwrap();
        fs::write(&added, b"partial").unwrap();
        recover(root, Some(&launcher)).unwrap();
        recover(root, Some(&launcher)).unwrap();
        assert_eq!(fs::read(&core).unwrap(), b"original");
        assert!(!added.exists());
        // Cut short behind the first file, which is back in its place (its copy is that file now): the next try goes on from there.
        plan_rollback(root, b"next", &paths).unwrap();
        fs::write(&added, b"partial").unwrap();
        fs::remove_file(root.join(JOURNAL).join("0")).unwrap();
        recover(root, Some(&launcher)).unwrap();
        assert_eq!((fs::read(&core).unwrap(), added.exists()), (b"original".to_vec(), false));
        // A copy that is damaged is not put anywhere, and the try after that can still have the right one.
        plan_rollback(root, b"next", &paths).unwrap();
        fs::write(&core, b"incomplete").unwrap();
        fs::write(root.join(JOURNAL).join("0"), b"damaged").unwrap();
        assert!(recover(root, Some(&launcher)).is_err());
        assert_eq!((fs::read(&core).unwrap(), root.join(JOURNAL).exists()), (b"incomplete".to_vec(), true));
        fs::write(root.join(JOURNAL).join("0"), b"original").unwrap();
        recover(root, Some(&launcher)).unwrap();
        assert_eq!(fs::read(&core).unwrap(), b"original");
        plan_rollback(root, b"next", &paths).unwrap();
        fs::write(&core, b"complete").unwrap();
        fs::write(root.join(JOURNAL).join("complete"), b"").unwrap();
        fs::write(&launcher, b"next").unwrap();
        recover(root, Some(&launcher)).unwrap();
        assert_eq!(fs::read(&core).unwrap(), b"complete");
        assert!(!root.join(JOURNAL).exists());
        let _lock = install_lock(root).unwrap();
        assert!(install_lock(root).is_err());
    }

    #[test]
    fn parses_sha256sums_lines() {
        let hash = "6d8e088e9e26c112fccf49f4655b974637f537947412da59fe8942ec71a720ae";
        let text = format!("# release sums\n{hash}  neat-win64.zip\n");
        assert_eq!(parse_checksum(&text, ASSET_NAME).as_deref(), Some(hash));
        assert_eq!(
            verified_digest(&text, "clemthohere/NEAT-Xbox-compatibility-layer", "0.2.5").unwrap(),
            hash
        );
        let star = format!("{} *dist/neat-win64.zip\n", hash.to_uppercase());
        assert_eq!(parse_checksum(&star, ASSET_NAME).as_deref(), Some(hash));
        assert_eq!(parse_checksum("badhash  neat-win64.zip", ASSET_NAME), None);
        assert!(verified_digest("badhash  neat-win64.zip", "clemthohere/NEAT-Xbox-compatibility-layer", "0.2.5").is_err());
        let bad_sig = format!("{text}# RSA-SHA256 {}\n", "00".repeat(384));
        assert!(verified_digest(&bad_sig, "clemthohere/NEAT-Xbox-compatibility-layer", "0.2.5").is_err());
    }

    #[test]
    fn archive_extraction_updates_release_files_and_preserves_user_data() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        let save_file = data_dir.join("settings.ini");
        fs::write(&save_file, b"heat_haze=off\n").unwrap();

        let zip_path = dir.path().join("release.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.start_file("neat.exe", opts).unwrap();
            zw.write_all(b"NEW-NEAT-CORE").unwrap();
            zw.start_file("neat-launcher.exe", opts).unwrap();
            zw.write_all(b"NEW-LAUNCHER").unwrap();
            zw.start_file("shader-replace/0123456789abcdef.pixel.dxil", opts)
                .unwrap();
            zw.write_all(b"SHADER").unwrap();
            // Disallowed entries (traversal and user data) must be ignored.
            zw.start_file("../escape.txt", opts).unwrap();
            zw.write_all(b"NOPE").unwrap();
            zw.start_file("data/settings.ini", opts).unwrap();
            zw.write_all(b"OVERWRITE").unwrap();
            zw.finish().unwrap();
        }

        let launcher = apply_archive(File::open(&zip_path).unwrap(), dir.path()).unwrap();
        assert_eq!(launcher.as_slice(), b"NEW-LAUNCHER");
        assert_eq!(fs::read(dir.path().join("neat.exe")).unwrap(), b"NEW-NEAT-CORE");
        assert_eq!(
            fs::read(dir.path().join("shader-replace/0123456789abcdef.pixel.dxil")).unwrap(),
            b"SHADER"
        );
        // User data untouched!
        assert_eq!(fs::read(&save_file).unwrap(), b"heat_haze=off\n");
        assert!(!dir.path().parent().unwrap().join("escape.txt").exists());
    }

    #[test]
    fn an_installation_without_its_native_program_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let (root, launcher) = (dir.path(), dir.path().join("neat-launcher.exe"));
        // (A launcher that is just built has nothing beside it: nothing is missing there.)
        assert!(!lacks_native(&launcher));
        fs::write(root.join("neat.exe"), b"").unwrap();
        assert!(lacks_native(&launcher));
        assert!(!lacks_native(&root.join("another.exe")));
        fs::create_dir(root.join("native")).unwrap();
        for file in ["hustler.exe", "pack-builder.exe"] {
            fs::write(root.join("native").join(file), b"").unwrap();
        }
        // (As an antivirus leaves it.)
        assert!(lacks_native(&launcher));
        fs::write(root.join("native").join("hustler_game.dll"), b"").unwrap();
        assert!(!lacks_native(&launcher));
    }

    #[test]
    fn a_native_shader_the_new_release_no_longer_has_goes_and_comes_back_with_the_version_before() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let put = |name: &str, what: &[u8]| {
            fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            fs::write(root.join(name), what).unwrap();
        };
        let old = ["native/shader-replace/00000000000000aa.pixel.dxil", "native/shader-replace/meshes/packed/00000000000000BB.mesh.dxil"];
        let not_ours = ["native/mods/load-order.txt", "native/render.pack"];
        for name in old.iter().chain(&not_ours).chain(&["neat.exe", "native/shader-replace/raw/00000000000000cc.compute.dxil"]) {
            put(name, b"old");
        }
        let release = |names: &[&str]| {
            let mut zip = zip::ZipWriter::new(tempfile::tempfile().unwrap());
            for name in names {
                zip.start_file(*name, SimpleFileOptions::default()).unwrap();
                zip.write_all(b"new").unwrap();
            }
            zip.finish().unwrap()
        };
        // (A release without the native program says nothing about its shaders.)
        apply_archive(release(&["neat.exe", "neat-launcher.exe"]), root).unwrap();
        assert!(old.iter().all(|name| root.join(name).is_file()));
        recover(root, None).unwrap();

        apply_archive(release(&["neat.exe", "neat-launcher.exe", "native/shader-replace/raw/00000000000000CC.compute.dxil"]), root).unwrap();
        assert!(old.iter().all(|name| !root.join(name).exists()));
        assert!(not_ours.iter().all(|name| fs::read(root.join(name)).unwrap() == b"old"));
        assert_eq!(fs::read(root.join("native/shader-replace/raw/00000000000000cc.compute.dxil")).unwrap(), b"new");
        recover(root, None).unwrap();
        assert!(old.iter().chain(&["neat.exe"]).all(|name| fs::read(root.join(name)).unwrap() == b"old"));
    }

    #[test]
    fn pinned_release_requires_our_repository_tag_and_asset() {
        let url = "https://github.com/example/neat/releases/download/v1.2.3/neat-win64.zip";
        assert!(release_asset("example/neat", "v1.2.3", ASSET_NAME, url));
        assert!(!release_asset("other/neat", "v1.2.3", ASSET_NAME, url));
        assert!(!release_asset("example/neat", "v1.2.4", ASSET_NAME, url));
        assert!(!release_asset("example/neat", "v1.2.3", CHECKSUMS_NAME, url));
        for name in ["native/hustler.exe", "native/shader-replace/raw/0123456789abcdef.compute.dxil", "native/shader-replace/meshes/packed/0123456789abcdef.mesh.dxil"] {
            assert_eq!(allowed_release_entry(name).as_deref(), Some(Path::new(name)));
        }
        assert!(allowed_release_entry("native").is_none());
        assert!(allowed_release_entry("vodka.exe").is_none());
        assert!(allowed_release_entry("larp.exe").is_none());
        assert!(allowed_release_entry("whiskey.exe").is_none());
        assert!(allowed_release_entry("scripts/.. /settings.ini").is_none());
        assert!(allowed_release_entry("scripts/asset:stream").is_none());
    }

    #[test]
    fn rollback_filtering_and_url_hardening() {
        let repo = "clemthohere/NEAT-Xbox-compatibility-layer";
        let mk = |tag: &str, draft: bool, with_sums: bool| GitHubRelease {
            tag_name: tag.into(),
            name: Some(format!("NEAT {tag}")),
            body: None,
            html_url: format!("https://github.com/{repo}/releases/tag/{tag}"),
            published_at: "2026-12-30T00:00:00Z".into(),
            draft,
            prerelease: false,
            assets: {
                let mut a = vec![GitHubAsset {
                    name: ASSET_NAME.into(),
                    browser_download_url: format!("https://github.com/{repo}/releases/download/{tag}/{ASSET_NAME}"),
                    size: 12345,
                }];
                if with_sums {
                    a.push(GitHubAsset {
                        name: CHECKSUMS_NAME.into(),
                        browser_download_url: format!("https://github.com/{repo}/releases/download/{tag}/{CHECKSUMS_NAME}"),
                        size: 128,
                    });
                }
                a
            },
        };
        let list = filter_releases(
            repo,
            vec![
                mk("v0.18.2", false, true),
                mk("v0.18.4", false, true),
                mk("v0.18.5-draft", true, true),
                mk("v0.18.1", false, false),
            ],
            "0.18.4",
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].tag, "v0.18.4");
        assert!(list[0].is_current);
        assert_eq!(list[1].tag, "v0.18.2");
        assert!(!list[1].is_current);

        // Hardened URL checks
        let good_zip = format!("https://github.com/{repo}/releases/download/v0.18.2/{ASSET_NAME}");
        let good_sums = format!("https://github.com/{repo}/releases/download/v0.18.2/{CHECKSUMS_NAME}");
        assert_eq!(
            validate_release_request(repo, "v0.18.2", &good_zip, &good_sums).unwrap(),
            "0.18.2"
        );
        for bad in [
            format!("http://github.com/{repo}/releases/download/v0.18.2/{ASSET_NAME}"),
            format!("https://github.com:443/{repo}/releases/download/v0.18.2/{ASSET_NAME}"),
            format!("https://user@github.com/{repo}/releases/download/v0.18.2/{ASSET_NAME}"),
            format!("https://github.com/{repo}/releases/download/v0.18.2/{ASSET_NAME}?evil=1"),
            format!("https://github.com/{repo}/releases/download/v0.18.2/{ASSET_NAME}#frag"),
            format!("https://github.com/evil/fork/releases/download/v0.18.2/{ASSET_NAME}"),
            format!("https://github.com/{repo}/releases/download/v0.18.3/{ASSET_NAME}"),
        ] {
            assert!(
                validate_release_request(repo, "v0.18.2", &bad, &good_sums).is_err(),
                "must reject {bad}"
            );
        }
        assert!(validate_release_request(repo, "../evil", &good_zip, &good_sums).is_err());
    }
}
