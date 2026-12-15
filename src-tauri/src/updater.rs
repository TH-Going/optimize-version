use crate::models::{AppSettings, UpdateCheckResult};
use serde::Deserialize;
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;
use url::Url;

const DEFAULT_GITHUB_REPO: &str = "TH-Going/optimize-version";
const FALLBACK_MIRROR: &str = "https://gh-proxy.com";

#[derive(Debug, Deserialize)]
struct LatestJson {
    version: String,
    notes: Option<String>,
    pub_date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseApi {
    tag_name: String,
    body: Option<String>,
    published_at: Option<String>,
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

fn effective_repo(settings: &AppSettings) -> &str {
    let repo = settings.github_repo.trim().trim_matches('/');
    if repo.is_empty() || repo.contains("YOUR_GITHUB_USER") || !repo.contains('/') {
        DEFAULT_GITHUB_REPO
    } else {
        repo
    }
}

fn is_newer_version(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim_start_matches('v')
            .split(['.', '-', '+'])
            .take(3)
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let c = parse(current);
    let l = parse(latest);
    for i in 0..3 {
        let cv = *c.get(i).unwrap_or(&0);
        let lv = *l.get(i).unwrap_or(&0);
        if lv > cv {
            return true;
        }
        if lv < cv {
            return false;
        }
    }
    false
}

fn build_endpoint_urls(settings: &AppSettings) -> Vec<String> {
    let repo = effective_repo(settings);
    let direct = format!(
        "https://github.com/{}/releases/latest/download/latest.json",
        repo
    );
    let mut urls = vec![direct.clone()];
    let mirror = settings.github_mirror_prefix.trim().trim_end_matches('/');
    if !mirror.is_empty() {
        urls.push(format!("{}/{}", mirror, direct));
    } else {
        urls.push(format!("{}/{}", FALLBACK_MIRROR, direct));
    }
    urls
}

pub async fn check_github_update(
    current_version: &str,
    settings: &AppSettings,
) -> UpdateCheckResult {
    let repo = effective_repo(settings);
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("WuxingStockPicker-Updater/2.0");
    if !settings.http_proxy.trim().is_empty() {
        if let Ok(p) = reqwest::Proxy::all(settings.http_proxy.trim()) {
            builder = builder.proxy(p);
        }
    }
    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            return UpdateCheckResult {
                status: "Error".to_string(),
                current_version: current_version.to_string(),
                latest_version: None,
                notes: None,
                pub_date: None,
                endpoint_used: None,
                download_url: None,
                can_auto_install: false,
                message: format!("网络客户端初始化失败（请检查代理格式）：{}", e),
            }
        }
    };

    let endpoints = build_endpoint_urls(settings);
    let mut last_err = String::new();

    // 1. 优先尝试 Tauri 更新清单 latest.json（直连 + 自动镜像兜底）
    for ep in &endpoints {
        match client.get(ep).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(info) = resp.json::<LatestJson>().await {
                    let newer = is_newer_version(current_version, &info.version);
                    return UpdateCheckResult {
                        status: if newer {
                            "UpdateAvailable".to_string()
                        } else {
                            "UpToDate".to_string()
                        },
                        current_version: current_version.to_string(),
                        latest_version: Some(info.version.clone()),
                        notes: info.notes,
                        pub_date: info.pub_date,
                        endpoint_used: Some(ep.clone()),
                        download_url: Some(format!(
                            "https://github.com/{}/releases/latest",
                            repo
                        )),
                        can_auto_install: true,
                        message: if newer {
                            format!(
                                "发现新版本 v{}，支持一键升级",
                                info.version.trim_start_matches('v')
                            )
                        } else {
                            format!("已是最新版本 v{}", current_version)
                        },
                    };
                }
            }
            Ok(resp) => {
                last_err = format!("HTTP {}", resp.status());
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }

    // 2. 回退 GitHub Releases API（兼容未签名 Release，直接给出 .exe 下载链接）
    let api_url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    match client.get(&api_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(rel) = resp.json::<GithubReleaseApi>().await {
                let newer = is_newer_version(current_version, &rel.tag_name);
                let exe_url = rel
                    .assets
                    .iter()
                    .find(|a| a.name.to_lowercase().ends_with(".exe"))
                    .map(|a| a.browser_download_url.clone())
                    .or(rel.html_url.clone());

                return UpdateCheckResult {
                    status: if newer {
                        "UpdateAvailable".to_string()
                    } else {
                        "UpToDate".to_string()
                    },
                    current_version: current_version.to_string(),
                    latest_version: Some(rel.tag_name.clone()),
                    notes: rel.body,
                    pub_date: rel.published_at,
                    endpoint_used: Some(api_url),
                    download_url: exe_url,
                    can_auto_install: false,
                    message: if newer {
                        format!(
                            "发现新版本 {}，点击右侧按钮下载最新安装包",
                            rel.tag_name
                        )
                    } else {
                        format!("已是最新版本 v{}", current_version)
                    },
                };
            }
        }
        Ok(resp) => {
            last_err = format!("HTTP {}", resp.status());
        }
        Err(e) => {
            last_err = e.to_string();
        }
    }

    UpdateCheckResult {
        status: "Error".to_string(),
        current_version: current_version.to_string(),
        latest_version: None,
        notes: None,
        pub_date: None,
        endpoint_used: None,
        download_url: Some(format!("https://github.com/{}/releases", repo)),
        can_auto_install: false,
        message: format!(
            "暂未检测到已发布版本或网络不可达（{}），可在下方高级网络设置配置代理",
            last_err
        ),
    }
}

pub async fn install_tauri_update(app: &AppHandle, settings: &AppSettings) -> anyhow::Result<String> {
    let endpoints: Vec<Url> = build_endpoint_urls(settings)
        .into_iter()
        .filter_map(|s| Url::parse(&s).ok())
        .collect();
    let mut builder = app.updater_builder().endpoints(endpoints)?;
    if !settings.http_proxy.trim().is_empty() {
        if let Ok(proxy_url) = Url::parse(settings.http_proxy.trim()) {
            builder = builder.proxy(proxy_url);
        }
    }
    let updater = builder.build()?;
    let Some(update) = updater.check().await? else {
        return Ok("当前已是最新版本".to_string());
    };
    let ver = update.version.clone();
    update.download_and_install(|_, _| {}, || {}).await?;
    Ok(format!("已下载并准备重启安装 v{}", ver))
}
