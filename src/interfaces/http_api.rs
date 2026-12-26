use crate::domain::gpu::{GpuPreference, GpuProcessScope};
use crate::domain::types::ThermalMode;
use crate::hal::wmi_client::ComGuard;
use crate::service::controller::HardwareController;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Zero-dependency localhost HTTP/1.1 JSON API (127.0.0.1:17620)
pub fn start_http_api(
    bind_addr: String,
    ctrl: HardwareController,
    stop_flag: Arc<AtomicBool>,
    on_notify_ui: Arc<dyn Fn(String) + Send + Sync>,
) {
    std::thread::spawn(move || {
        let _com = ComGuard::init();
        let listener = match TcpListener::bind(&bind_addr) {
            Ok(l) => l,
            Err(_) => return,
        };
        let _ = listener.set_nonblocking(true);
        while !stop_flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                    let mut buf = [0u8; 8192];
                    if let Ok(n) = stream.read(&mut buf) {
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let (status, body) = handle_http_request(&req, &ctrl, &on_notify_ui);
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(80));
                }
                Err(_) => break,
            }
        }
    });
}

pub fn handle_http_request(
    req: &str,
    ctrl: &HardwareController,
    on_notify_ui: &Arc<dyn Fn(String) + Send + Sync>,
) -> (&'static str, String) {
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");
    let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("").trim();
    let json_body: serde_json::Value =
        serde_json::from_str(body_str).unwrap_or(serde_json::Value::Null);

    match (method, path) {
        ("GET", "/api/status") => {
            let st = ctrl.status_cached();
            ("200 OK", serde_json::to_string_pretty(&st).unwrap_or_default())
        }
        ("GET", "/api/status?full=1") => {
            let st = ctrl.status_full();
            ("200 OK", serde_json::to_string_pretty(&st).unwrap_or_default())
        }
        ("GET", "/api/probe") => {
            let rep = ctrl.build_probe_report();
            ("200 OK", serde_json::to_string_pretty(&rep).unwrap_or_default())
        }
        ("GET", "/api/nvram") => {
            let nv = ctrl.read_nvram();
            ("200 OK", serde_json::to_string_pretty(&nv).unwrap_or_default())
        }
        ("GET", "/api/bios") => match ctrl.list_bios_attrs_with_risk() {
            Ok(list) => ("200 OK", serde_json::to_string_pretty(&list).unwrap_or_default()),
            Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
        },
        ("GET", "/api/services") => {
            let svcs = ctrl.list_services();
            ("200 OK", serde_json::to_string_pretty(&svcs).unwrap_or_default())
        }
        ("GET", "/api/config") => {
            let c = ctrl.config_snapshot();
            ("200 OK", serde_json::to_string_pretty(&c).unwrap_or_default())
        }
        ("POST", "/api/config/reset") => match ctrl.reset_config_to_defaults() {
            Ok(c) => {
                on_notify_ui("软件默认配置已恢复".into());
                ("200 OK", serde_json::to_string_pretty(&c).unwrap_or_default())
            }
            Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
        },
        ("GET", "/api/baseline") => match ctrl.load_baseline() {
            Some(b) => ("200 OK", serde_json::to_string_pretty(&b).unwrap_or_default()),
            None => ("404 Not Found", serde_json::json!({"error": "baseline not captured yet"}).to_string()),
        },
        ("POST", "/api/baseline/restore") => match ctrl.restore_baseline() {
            Ok(s) => {
                on_notify_ui("已一键还原原始硬件状态".into());
                ("200 OK", serde_json::json!({"ok": true, "restored": s}).to_string())
            }
            Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
        },
        ("POST", "/api/thermal") => {
            let mode_s = json_body["mode"].as_str().unwrap_or("");
            match ThermalMode::from_str(mode_s) {
                Some(m) => match ctrl.set_thermal(m, true, None) {
                    Ok(()) => {
                        on_notify_ui(format!("散热模式: {}", m.zh_name()));
                        ("200 OK", serde_json::json!({"ok": true, "mode": m.key()}).to_string())
                    }
                    Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
                },
                None => ("400 Bad Request", serde_json::json!({"error": "invalid mode"}).to_string()),
            }
        }
        ("POST", "/api/charge") => {
            let mode_s = json_body["mode"].as_str().unwrap_or("custom");
            let start = json_body["start"].as_u64().map(|x| x as u32);
            let stop = json_body["stop"].as_u64().map(|x| x as u32);
            match ctrl.set_charge_mode(mode_s, start, stop) {
                Ok(()) => {
                    on_notify_ui(format!("充电策略已更新: {mode_s}"));
                    ("200 OK", serde_json::json!({"ok": true}).to_string())
                }
                Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
            }
        }
        ("POST", "/api/refresh") => {
            let hz = json_body["hz"].as_u64().unwrap_or(60) as u32;
            match ctrl.set_refresh_rate(hz) {
                Ok(actual) => {
                    on_notify_ui(format!("屏幕刷新率: {actual} Hz"));
                    ("200 OK", serde_json::json!({"ok": true, "hz": actual}).to_string())
                }
                Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
            }
        }
        ("POST", "/api/brightness") => {
            let pct = json_body["pct"].as_u64().unwrap_or(50) as u8;
            match ctrl.set_brightness(pct) {
                Ok(()) => ("200 OK", serde_json::json!({"ok": true, "pct": pct}).to_string()),
                Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
            }
        }
        ("POST", "/api/kbd") => {
            let level = json_body["level"].as_str().unwrap_or("off");
            match ctrl.set_kbd_backlight(level) {
                Ok(()) => {
                    on_notify_ui(format!("键盘背光: {level}"));
                    ("200 OK", serde_json::json!({"ok": true}).to_string())
                }
                Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
            }
        }
        ("GET", "/api/gpu/apps") | ("GET", "/api/gpu/apps?scope=dgpu") => {
            let apps = ctrl.scan_gpu_apps(GpuProcessScope::Discrete);
            ("200 OK", serde_json::to_string_pretty(&apps).unwrap_or_default())
        }
        ("GET", "/api/gpu/apps?scope=igpu") => {
            let apps = ctrl.scan_gpu_apps(GpuProcessScope::Integrated);
            ("200 OK", serde_json::to_string_pretty(&apps).unwrap_or_default())
        }
        ("GET", "/api/gpu/apps?scope=all") => {
            let apps = ctrl.scan_gpu_apps(GpuProcessScope::All);
            ("200 OK", serde_json::to_string_pretty(&apps).unwrap_or_default())
        }
        ("GET", "/api/gpu/prefs") => {
            let rules = ctrl.list_gpu_pref_rules();
            let backup_count = ctrl.gpu_prefs_backup_count();
            (
                "200 OK",
                serde_json::to_string_pretty(&serde_json::json!({
                    "backup_count": backup_count,
                    "rules": rules,
                }))
                .unwrap_or_default(),
            )
        }
        ("POST", "/api/gpu/pref") => {
            let target = json_body["target"].as_str().unwrap_or("");
            let pref_s = json_body["preference"].as_str().unwrap_or("");
            match GpuPreference::from_str_arg(pref_s) {
                Some(pref) => match ctrl.set_app_gpu_preference(target, pref) {
                    Ok(()) => (
                        "200 OK",
                        serde_json::json!({ "ok": true, "target": target, "preference": pref.key() })
                            .to_string(),
                    ),
                    Err(e) => ("400 Bad Request", serde_json::json!({"error": e}).to_string()),
                },
                None => (
                    "400 Bad Request",
                    serde_json::json!({"error": "invalid preference (use auto|igpu|dgpu)"}).to_string(),
                ),
            }
        }
        ("POST", "/api/gpu/restore-prefs") => match ctrl.restore_gpu_prefs_registry() {
            Ok((restored, removed)) => (
                "200 OK",
                serde_json::json!({"ok": true, "restored": restored, "removed": removed}).to_string(),
            ),
            Err(e) => ("404 Not Found", serde_json::json!({"error": e}).to_string()),
        },
        ("POST", "/api/gpu") => {
            let action = json_body["action"].as_str().unwrap_or("status");
            match action {
                "d3" | "d3_sleep" => match ctrl.enter_gpu_d3_sleep(false) {
                    Ok((st, killed)) => {
                        on_notify_ui(format!("显卡 D3 休眠 (已释放 {killed} 应用)"));
                        ("200 OK", serde_json::json!({"ok": true, "killed": killed, "gpu": st}).to_string())
                    }
                    Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
                },
                "eco" => match ctrl.set_gpu_eco(true, false) {
                    Ok(st) => {
                        on_notify_ui("显卡模式: Eco 纯核显".into());
                        ("200 OK", serde_json::to_string(&st).unwrap_or_default())
                    }
                    Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
                },
                "standard" => match ctrl.set_gpu_eco(false, false) {
                    Ok(st) => {
                        on_notify_ui("显卡模式: Standard 混合".into());
                        ("200 OK", serde_json::to_string(&st).unwrap_or_default())
                    }
                    Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
                },
                "kill_apps" => {
                    let killed = ctrl.kill_gpu_apps();
                    ("200 OK", serde_json::json!({"ok": true, "killed": killed}).to_string())
                }
                _ => {
                    let st = ctrl.get_gpu_status();
                    ("200 OK", serde_json::to_string(&st).unwrap_or_default())
                }
            }
        }
        ("POST", "/api/sensor") => {
            let enable = json_body["enable"].as_bool().unwrap_or(false);
            match ctrl.set_motion_sensor_enabled(enable) {
                Ok(st) => {
                    on_notify_ui(if enable {
                        "重力传感器: 已启用".into()
                    } else {
                        "重力传感器: 已禁用 (防晃动降频)".into()
                    });
                    ("200 OK", serde_json::to_string(&st).unwrap_or_default())
                }
                Err(e) => ("500 Internal Server Error", serde_json::json!({"error": e}).to_string()),
            }
        }
        ("POST", "/api/bios") => {
            let name = json_body["name"].as_str().unwrap_or("");
            let val = json_body["value"].as_str().unwrap_or("");
            let allow_danger = json_body["allow_danger"].as_bool().unwrap_or(false);
            match ctrl.set_bios_attr_guarded(name, val, allow_danger) {
                Ok(()) => ("200 OK", serde_json::json!({"ok": true, "name": name, "value": val}).to_string()),
                Err(e) => ("403 Forbidden", serde_json::json!({"error": e}).to_string()),
            }
        }
        _ => (
            "404 Not Found",
            serde_json::json!({
                "error": "unknown endpoint",
                "endpoints": [
                    "GET /api/status", "GET /api/status?full=1", "GET /api/nvram", "GET /api/bios",
                    "GET /api/services", "GET /api/config", "GET /api/gpu/apps?scope=dgpu|igpu|all",
                    "GET /api/gpu/prefs", "POST /api/gpu/pref", "POST /api/gpu/restore-prefs",
                    "POST /api/thermal", "POST /api/charge", "POST /api/refresh",
                    "POST /api/brightness", "POST /api/kbd", "POST /api/gpu",
                    "POST /api/sensor", "POST /api/bios"
                ]
            })
            .to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::config::AppConfig;

    #[test]
    fn http_api_blocks_dangerous_bios_with_403_and_returns_config_200() {
        let ctrl = HardwareController::new(AppConfig::default());
        let noop: Arc<dyn Fn(String) + Send + Sync> = Arc::new(|_| {});

        let (st_cfg, body_cfg) = handle_http_request("GET /api/config HTTP/1.1\r\n\r\n", &ctrl, &noop);
        assert_eq!(st_cfg, "200 OK");
        assert!(body_cfg.contains("127.0.0.1:17620"));

        let req_danger = "POST /api/bios HTTP/1.1\r\nContent-Type: application/json\r\n\r\n{\"name\":\"RemoteWipeInternalDrives\",\"value\":\"Disabled\"}";
        let (st_blk, body_blk) = handle_http_request(req_danger, &ctrl, &noop);
        assert_eq!(st_blk, "403 Forbidden");
        assert!(body_blk.contains("BLOCKED_DANGER"));

        let (st_404, _) = handle_http_request("GET /api/nonexistent HTTP/1.1\r\n\r\n", &ctrl, &noop);
        assert_eq!(st_404, "404 Not Found");
    }
}
