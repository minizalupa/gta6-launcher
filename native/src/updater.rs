use serde::Serialize;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::Command;

use crate::common::{APP_VERSION, DEFAULT_GITHUB_REPO, RUNTIME_ASSET_NAME};

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseItem {
    pub tag: String,
    pub version: String,
    pub title: String,
    pub notes: String,
    pub published_at: String,
    pub download_url: String,
    pub asset_name: String,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub ok: bool,
    pub current_version: String,
    pub latest_version: String,
    pub tag: String,
    pub update_available: bool,
    pub notes: String,
    pub download_url: String,
    pub asset_name: String,
    pub releases: Vec<ReleaseItem>,
    pub error: Option<String>,
}

pub fn parse_version(v: &str) -> Vec<u32> {
    let cleaned = v.trim().trim_start_matches(['v', 'V']);
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in cleaned.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse::<u32>() {
                nums.push(n);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        if let Ok(n) = cur.parse::<u32>() {
            nums.push(n);
        }
    }
    if nums.is_empty() {
        nums.push(0);
    }
    nums
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    parse_version(remote) > parse_version(local)
}

fn extract_tag_text(block: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    if let Some(start) = block.find(&open) {
        if let Some(gt) = block[start..].find('>') {
            let content_start = start + gt + 1;
            if let Some(end) = block[content_start..].find(&close) {
                return block[content_start..content_start + end].to_string();
            }
        }
    }
    String::new()
}

fn extract_link_href(block: &str) -> String {
    if let Some(pos) = block.find("<link") {
        let rest = &block[pos..];
        if let Some(end) = rest.find('>') {
            let tag = &rest[..end];
            if let Some(hp) = tag.find("href=\"") {
                let after = &tag[hp + 6..];
                if let Some(q) = after.find('"') {
                    return after[..q].to_string();
                }
            }
        }
    }
    String::new()
}

fn html_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn strip_html(raw: &str) -> String {
    let decoded = html_unescape(raw);
    let with_breaks = decoded
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("</p>", "\n")
        .replace("</li>", "\n")
        .replace("</h2>", "\n")
        .replace("</h3>", "\n")
        .replace("<li>", "• ");
    let mut out = String::with_capacity(with_breaks.len());
    let mut in_tag = false;
    for ch in with_breaks.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn check_github_updates(repo_opt: Option<&str>) -> UpdateCheckResult {
    let repo = repo_opt
        .map(|s| s.trim().trim_matches('/'))
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_GITHUB_REPO);

    let url = format!("https://github.com/{repo}/releases.atom");
    let body = match ureq::get(&url).set("User-Agent", "GTA6-Launcher").call() {
        Ok(resp) => match resp.into_string() {
            Ok(s) => s,
            Err(e) => {
                return UpdateCheckResult {
                    ok: false,
                    current_version: APP_VERSION.to_string(),
                    latest_version: APP_VERSION.to_string(),
                    tag: String::new(),
                    update_available: false,
                    notes: String::new(),
                    download_url: String::new(),
                    asset_name: String::new(),
                    releases: vec![],
                    error: Some(format!("Failed to read update feed: {e}")),
                };
            }
        },
        Err(e) => {
            return UpdateCheckResult {
                ok: false,
                current_version: APP_VERSION.to_string(),
                latest_version: APP_VERSION.to_string(),
                tag: String::new(),
                update_available: false,
                notes: String::new(),
                download_url: String::new(),
                asset_name: String::new(),
                releases: vec![],
                error: Some(format!("Failed to check for updates: {e}")),
            };
        }
    };

    let mut releases = Vec::new();
    for chunk in body.split("<entry>").skip(1) {
        let entry = chunk.split("</entry>").next().unwrap_or(chunk);
        let href = extract_link_href(entry);
        let tag = href.trim_end_matches('/').rsplit('/').next().unwrap_or("").trim().to_string();
        if tag.is_empty() {
            continue;
        }
        let ver = tag.trim_start_matches(['v', 'V']).to_string();
        let title = html_unescape(extract_tag_text(entry, "title").trim());
        let updated = extract_tag_text(entry, "updated");
        let date = updated.chars().take(10).collect::<String>();
        let notes = strip_html(&extract_tag_text(entry, "content"));
        let asset_name = "GTA6Launcher_Setup.exe".to_string();
        let dl_url = format!("https://github.com/{repo}/releases/download/{tag}/{asset_name}");

        releases.push(ReleaseItem {
            is_current: parse_version(&ver) == parse_version(APP_VERSION),
            tag,
            version: ver,
            title,
            notes,
            published_at: date,
            download_url: dl_url,
            asset_name,
        });
    }

    releases.sort_by(|a, b| parse_version(&b.version).cmp(&parse_version(&a.version)));

    if let Some(latest) = releases.first().cloned() {
        UpdateCheckResult {
            ok: true,
            current_version: APP_VERSION.to_string(),
            latest_version: latest.version.clone(),
            tag: latest.tag.clone(),
            update_available: is_newer(&latest.version, APP_VERSION),
            notes: latest.notes.clone(),
            download_url: latest.download_url.clone(),
            asset_name: latest.asset_name.clone(),
            releases,
            error: None,
        }
    } else {
        UpdateCheckResult {
            ok: true,
            current_version: APP_VERSION.to_string(),
            latest_version: APP_VERSION.to_string(),
            tag: String::new(),
            update_available: false,
            notes: String::new(),
            download_url: String::new(),
            asset_name: String::new(),
            releases,
            error: None,
        }
    }
}

pub fn download_and_launch_setup<F>(download_url: &str, asset_name: &str, mut on_progress: F) -> Result<(), String>
where
    F: FnMut(u32),
{
    let tmp_dir = std::env::temp_dir().join("GTA6Launcher_Update");
    fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let target = tmp_dir.join(if asset_name.is_empty() { "GTA6Launcher_Setup.exe" } else { asset_name });

    let resp = ureq::get(download_url)
        .set("User-Agent", "GTA6-Launcher")
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let total: u64 = resp
        .header("Content-Length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut reader = resp.into_reader();
    let mut file = File::create(&target).map_err(|e| format!("Cannot create file: {e}"))?;
    let mut buf = [0u8; 65536];
    let mut downloaded: u64 = 0;
    let mut last_pct = 0u32;

    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Read error: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("Write error: {e}"))?;
        downloaded += n as u64;
        if total > 0 {
            let pct = ((downloaded * 100) / total).min(100) as u32;
            if pct != last_pct {
                last_pct = pct;
                on_progress(pct);
            }
        }
    }
    drop(file);
    on_progress(100);

    Command::new(&target)
        .spawn()
        .map_err(|e| format!("Failed to start installer: {e}"))?;
    Ok(())
}

pub fn download_larp_runtime<F>(target_dir: &Path, mut on_progress: F) -> Result<(), String>
where
    F: FnMut(u32, String),
{
    let url = format!(
        "https://github.com/{DEFAULT_GITHUB_REPO}/releases/latest/download/{RUNTIME_ASSET_NAME}"
    );
    let tmp_dir = std::env::temp_dir().join("GTA6Launcher_Runtime");
    fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let zip_path = tmp_dir.join(RUNTIME_ASSET_NAME);

    on_progress(2, "Connecting to GitHub Releases...".to_string());
    let resp = ureq::get(&url)
        .set("User-Agent", "GTA6-Launcher")
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let total: u64 = resp
        .header("Content-Length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut reader = resp.into_reader();
    let mut file = File::create(&zip_path).map_err(|e| format!("Cannot create zip: {e}"))?;
    let mut buf = [0u8; 131072];
    let mut downloaded: u64 = 0;
    let mut last_pct = 2u32;

    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Read error: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("Write error: {e}"))?;
        downloaded += n as u64;
        if total > 0 {
            let pct = (3 + (downloaded * 82) / total).min(85) as u32;
            if pct != last_pct {
                last_pct = pct;
                let mb_done = downloaded as f64 / (1024.0 * 1024.0);
                let mb_tot = total as f64 / (1024.0 * 1024.0);
                on_progress(pct, format!("Downloading Larp Runtime... {mb_done:.1} / {mb_tot:.1} MB"));
            }
        }
    }
    drop(file);

    on_progress(88, "Extracting Larp Runtime files...".to_string());
    fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
    let zf = File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(zf).map_err(|e| format!("Invalid zip: {e}"))?;
    let count = archive.len().max(1);

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        if let Some(first) = rel.components().next() {
            let top = first.as_os_str().to_string_lossy().to_ascii_lowercase();
            if top == "data" || top == "cache" || top == "logs" {
                continue;
            }
        }
        let out_path = target_dir.join(&rel);
        if entry.is_dir() {
            let _ = fs::create_dir_all(&out_path);
        } else {
            if let Some(parent) = out_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        }
        if i % 5 == 0 {
            let pct = (88 + ((i + 1) * 12) / count).min(99) as u32;
            on_progress(pct, "Extracting Larp Runtime files...".to_string());
        }
    }

    let _ = fs::remove_file(&zip_path);
    on_progress(100, "NVIDIA Larp Runtime installed!".to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_live_atom_feed() {
        let res = check_github_updates(None);
        println!("OK={} LATEST={} CUR={} AVAIL={} COUNT={} ERR={:?}",
            res.ok, res.latest_version, res.current_version, res.update_available, res.releases.len(), res.error);
        assert!(res.ok, "Update check failed: {:?}", res.error);
        assert!(!res.releases.is_empty(), "No releases parsed from atom feed!");
    }
}
