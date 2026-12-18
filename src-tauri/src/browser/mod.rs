//! Navegador embutido: um por projeto, usado pelo usuário e pelos agentes ao mesmo tempo. Aqui fica o que ele sabe
//! fazer; a janela nativa é do binário, atrás de `Engine`. A conversa é pelo protocolo do DevTools, por dentro do
//! processo: nenhuma porta é aberta.

#[cfg(test)]
mod tests;
mod tools;

pub use tools::{is_local, Ask};

use anyhow::{anyhow, bail, ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ts_rs::TS;

const PAGE_JS: &str = include_str!("page.js");
const MAX_LOGS: usize = 500;
const MAX_LOG_TEXT: usize = 2000;
/// Sem ninguém olhando nem usando por este tempo, a página para de desenhar.
const REST: Duration = Duration::from_secs(30);

/// Eventos que a janela nativa repassa a `Browser::on_event`, além de `title`.
pub const EVENTS: &[&str] = &[
    "Page.frameNavigated", "Page.navigatedWithinDocument", "Page.frameStartedLoading", "Page.frameStoppedLoading",
    "Page.javascriptDialogOpening", "Page.javascriptDialogClosed", "Runtime.consoleAPICalled", "Runtime.exceptionThrown",
    "Log.entryAdded", "Network.requestWillBeSent", "Network.responseReceived", "Network.loadingFailed",
];

/// Pixels físicos dentro da janela do app.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, TS)]
#[ts(export, export_to = "types.ts")]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A janela nativa. Os métodos são chamados de qualquer thread, menos a da interface.
pub trait Engine: Send + Sync {
    fn create(&self, id: &str, data_dir: &Path) -> Result<()>;
    fn call(&self, id: &str, method: &str, params: Value, reply: mpsc::Sender<Result<Value>>);
    /// Sem `rect`, fica fora da tela com o tamanho dado. `resting` = nem desenha.
    fn place(&self, id: &str, rect: Option<Rect>, size: (i32, i32), resting: bool);
    fn devtools(&self, id: &str);
    fn close(&self, id: &str);
}

/// Aparelho simulado. Largura 0 = o tamanho do painel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "types.ts")]
pub struct Device {
    pub width: u32,
    pub height: u32,
    pub dpr: f64,
    pub mobile: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct BrowserState {
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub device: Device,
    /// Erros registrados desde a última limpeza.
    pub errors: u32,
    /// Nome do agente que está usando agora.
    pub agent: String,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "types.ts")]
pub struct LogLine {
    #[ts(type = "number")]
    pub at: i64,
    /// log, warn, error ou network.
    pub kind: String,
    pub bad: bool,
    pub text: String,
}

struct Tab {
    id: String,
    state: Mutex<BrowserState>,
    logs: Mutex<VecDeque<LogLine>>,
    /// Aviso (alert, confirm) que a página abriu e que a deixa parada.
    dialog: Mutex<Option<String>>,
    requests: Mutex<HashMap<String, String>>,
    frame: Mutex<String>,
    /// Lugar na tela e escala com que o aparelho cabe nele.
    spot: Mutex<(Option<Rect>, f64)>,
    last_use: Mutex<Instant>,
    /// Um agente de cada vez.
    turn: Mutex<()>,
}

type Changed = Box<dyn Fn(&str, &BrowserState) + Send + Sync>;

#[derive(Default)]
pub struct Browser {
    engine: OnceLock<Box<dyn Engine>>,
    changed: OnceLock<Changed>,
    tabs: Mutex<HashMap<String, Arc<Tab>>>,
    opening: Mutex<()>,
}

impl Browser {
    pub fn set_engine(&self, engine: Box<dyn Engine>) {
        let _ = self.engine.set(engine);
    }
    pub(crate) fn set_listener(&self, f: Changed) {
        let _ = self.changed.set(f);
    }
    fn engine(&self) -> Result<&dyn Engine> {
        self.engine.get().map(|e| &**e).ok_or_else(|| anyhow!("o navegador não está disponível"))
    }
    fn tab(&self, id: &str) -> Result<Arc<Tab>> {
        let found = self.tabs.lock().unwrap().get(id).cloned();
        found.ok_or_else(|| anyhow!("o navegador está fechado; abra com browser_open"))
    }

    fn update(&self, t: &Tab, change: impl FnOnce(&mut BrowserState)) {
        let mut st = t.state.lock().unwrap();
        let before = st.clone();
        change(&mut st);
        let now = (*st != before).then(|| st.clone());
        drop(st);
        if let (Some(now), Some(f)) = (now, self.changed.get()) {
            f(&t.id, &now);
        }
    }

    pub fn state(&self, id: &str) -> Option<BrowserState> {
        self.tab(id).ok().map(|t| t.state.lock().unwrap().clone())
    }
    pub fn logs(&self, id: &str) -> Vec<LogLine> {
        self.tab(id).map(|t| t.logs.lock().unwrap().iter().cloned().collect()).unwrap_or_default()
    }
    pub fn clear_logs(&self, id: &str) {
        if let Ok(t) = self.tab(id) {
            t.logs.lock().unwrap().clear();
            self.update(&t, |s| s.errors = 0);
        }
    }

    /// Abre o navegador do projeto, se preciso. Login e cookies ficam separados por projeto.
    fn ensure(&self, id: &str, data_dir: &Path) -> Result<Arc<Tab>> {
        let _one = self.opening.lock().unwrap();
        if let Ok(t) = self.tab(id) {
            return Ok(t);
        }
        let engine = self.engine()?;
        let t = Arc::new(Tab {
            id: id.into(),
            state: Default::default(),
            logs: Default::default(),
            dialog: Default::default(),
            requests: Default::default(),
            frame: Default::default(),
            spot: Mutex::new((None, 1.0)),
            last_use: Mutex::new(Instant::now()),
            turn: Default::default(),
        });
        self.tabs.lock().unwrap().insert(id.into(), t.clone());
        let ready = engine.create(id, &folder(data_dir, id)).and_then(|()| {
            for domain in ["Page", "Runtime", "Log", "Network"] {
                self.cdp(&t, &format!("{domain}.enable"), json!({}))?;
            }
            // Sem isto, digitar exigiria tirar o foco de onde o usuário está.
            self.cdp(&t, "Emulation.setFocusEmulationEnabled", json!({"enabled": true}))?;
            self.relayout(&t)
        });
        if let Err(e) = ready {
            self.close(id);
            return Err(e);
        }
        Ok(t)
    }

    pub fn open(&self, id: &str, data_dir: &Path, url: &str) -> Result<()> {
        let url = normalize(url)?;
        let t = self.ensure(id, data_dir)?;
        self.navigate(&t, &url)
    }

    fn navigate(&self, t: &Tab, url: &str) -> Result<()> {
        self.update(t, |s| {
            s.url = url.into();
            s.loading = true;
        });
        let r = self.cdp(t, "Page.navigate", json!({"url": url}));
        let failed = match &r {
            Ok(v) => v["errorText"].as_str().filter(|w| !w.is_empty() && *w != "net::ERR_ABORTED").map(explain),
            Err(e) => Some(e.to_string()),
        };
        if let Some(why) = failed {
            self.update(t, |s| s.loading = false);
            bail!("a página não abriu: {why}");
        }
        Ok(())
    }

    /// back, forward ou reload.
    pub fn go(&self, id: &str, how: &str) -> Result<()> {
        let t = self.tab(id)?;
        if how == "reload" {
            return self.cdp(&t, "Page.reload", json!({})).map(drop);
        }
        let h = self.cdp(&t, "Page.getNavigationHistory", json!({}))?;
        let at = h["currentIndex"].as_i64().unwrap_or(0) + if how == "back" { -1 } else { 1 };
        let entry = usize::try_from(at).ok().and_then(|i| h["entries"].get(i));
        let entry = entry.ok_or_else(|| anyhow!("não há página para onde ir"))?;
        self.cdp(&t, "Page.navigateToHistoryEntry", json!({"entryId": entry["id"]})).map(drop)
    }

    /// Onde o painel está na tela e a escala com que o aparelho cabe nele. Vazio = escondido.
    pub fn place(&self, id: &str, rect: Option<Rect>, scale: f64) -> Result<()> {
        let t = self.tab(id)?;
        let spot = (rect, scale.clamp(0.1, 1.0));
        let before = std::mem::replace(&mut *t.spot.lock().unwrap(), spot);
        *t.last_use.lock().unwrap() = Instant::now();
        self.show(&t, false)?;
        // Só a escala mexe na página; lugar e tamanho são da janela.
        if before.1 == spot.1 && before.0.is_some() == rect.is_some() {
            return Ok(());
        }
        self.metrics(&t)
    }

    pub fn set_device(&self, id: &str, device: Device) -> Result<()> {
        let t = self.tab(id)?;
        let sane = 240..=4000;
        ensure!(
            device.width == 0 || (sane.contains(&device.width) && sane.contains(&device.height)),
            "o tamanho precisa estar entre 240 e 4000"
        );
        self.update(&t, |s| s.device = device);
        self.relayout(&t)
    }

    fn show(&self, t: &Tab, resting: bool) -> Result<()> {
        let d = t.state.lock().unwrap().device.clone();
        let size = if d.width == 0 { (1280, 800) } else { (d.width as i32, d.height as i32) };
        let rect = t.spot.lock().unwrap().0;
        self.engine()?.place(&t.id, rect, size, resting && rect.is_none());
        Ok(())
    }

    /// Quanto a página está reduzida na tela: só quando simula um aparelho e alguém está vendo.
    fn scale(&self, t: &Tab) -> f64 {
        let (rect, scale) = *t.spot.lock().unwrap();
        if rect.is_some() && t.state.lock().unwrap().device.width > 0 { scale } else { 1.0 }
    }

    fn metrics(&self, t: &Tab) -> Result<()> {
        let d = t.state.lock().unwrap().device.clone();
        if d.width == 0 {
            return self.cdp(t, "Emulation.clearDeviceMetricsOverride", json!({})).map(drop);
        }
        let p = json!({
            "width": d.width, "height": d.height, "deviceScaleFactor": d.dpr, "mobile": d.mobile,
            "screenWidth": d.width, "screenHeight": d.height, "scale": self.scale(t),
        });
        self.cdp(t, "Emulation.setDeviceMetricsOverride", p).map(drop)
    }

    fn relayout(&self, t: &Tab) -> Result<()> {
        self.show(t, false)?;
        self.metrics(t)?;
        let d = t.state.lock().unwrap().device.clone();
        let points = if d.mobile { 5 } else { 1 };
        self.cdp(t, "Emulation.setTouchEmulationEnabled", json!({"enabled": d.mobile, "maxTouchPoints": points}))?;
        let form = if d.mobile { "mobile" } else { "desktop" };
        self.cdp(t, "Emulation.setEmitTouchEventsForMouse", json!({"enabled": d.mobile, "configuration": form}))?;
        let agent = match (d.mobile, d.width) {
            (false, _) => "",
            (true, ..=480) => "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36",
            (true, _) => "Mozilla/5.0 (Linux; Android 15; SM-X710) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
        };
        self.cdp(t, "Emulation.setUserAgentOverride", json!({"userAgent": agent})).map(drop)
    }

    pub fn devtools(&self, id: &str) -> Result<()> {
        self.tab(id)?;
        self.engine()?.devtools(id);
        Ok(())
    }

    /// Fecha e libera a memória. Login e cookies continuam guardados.
    pub fn close(&self, id: &str) {
        let had = self.tabs.lock().unwrap().remove(id).is_some();
        if let (true, Ok(e)) = (had, self.engine()) {
            e.close(id);
        }
    }

    /// Fecha e apaga login, cookies e tudo o que os sites guardaram.
    pub fn forget(&self, id: &str, data_dir: &Path) -> Result<()> {
        self.close(id);
        let dir = folder(data_dir, id);
        for _ in 0..50 {
            // Os processos do navegador levam um instante para soltar os arquivos.
            if !dir.exists() || std::fs::remove_dir_all(&dir).is_ok() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        bail!("os dados do navegador ainda estão em uso; tente de novo")
    }

    /// Imagem da parte visível, em JPEG e base64, com um pixel por ponto da página.
    pub fn picture(&self, id: &str, full: bool) -> Result<String> {
        let t = self.tab(id)?;
        self.wake(&t)?;
        let m = self.cdp(&t, "Page.getLayoutMetrics", json!({}))?;
        let n = |v: &Value| v.as_f64().unwrap_or(0.0);
        let dpr = n(&self.eval(&t, "devicePixelRatio", None)?).max(0.1);
        let (v, c) = (&m["cssVisualViewport"], &m["cssContentSize"]);
        let (x, y, width, height) = if full {
            (0.0, 0.0, n(&c["width"]), n(&c["height"]).min(8000.0))
        } else {
            (n(&v["pageX"]), n(&v["pageY"]), n(&v["clientWidth"]), n(&v["clientHeight"]))
        };
        let clip = json!({"x": x, "y": y, "width": width, "height": height, "scale": 1.0 / dpr});
        let p = json!({"format": "jpeg", "quality": 75, "clip": clip, "captureBeyondViewport": full});
        let r = self.cdp(&t, "Page.captureScreenshot", p)?;
        Ok(r["data"].as_str().unwrap_or_default().into())
    }

    /// Volta a desenhar, se estava parada fora da tela.
    fn wake(&self, t: &Tab) -> Result<()> {
        *t.last_use.lock().unwrap() = Instant::now();
        self.show(t, false)
    }

    /// Chamado de tempos em tempos: página que ninguém vê nem usa não gasta processador.
    pub(crate) fn rest_idle(&self) {
        let tabs: Vec<_> = self.tabs.lock().unwrap().values().cloned().collect();
        for t in tabs {
            if t.last_use.lock().unwrap().elapsed() > REST && t.spot.lock().unwrap().0.is_none() {
                let _ = self.show(&t, true);
            }
        }
    }

    // --- protocolo ---

    fn cdp(&self, t: &Tab, method: &str, params: Value) -> Result<Value> {
        self.cdp_for(t, method, params, Duration::from_secs(20))
    }

    fn cdp_for(&self, t: &Tab, method: &str, params: Value, limit: Duration) -> Result<Value> {
        let (tx, rx) = mpsc::channel();
        self.engine()?.call(&t.id, method, params, tx);
        let end = Instant::now() + limit;
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(r) => return r,
                Err(RecvTimeoutError::Disconnected) => bail!("o navegador foi fechado"),
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(d) = t.dialog.lock().unwrap().as_ref().filter(|_| !method.contains("JavaScriptDialog")) {
                        bail!("{d}");
                    }
                    ensure!(Instant::now() < end, "a página não respondeu em {} s", limit.as_secs());
                }
            }
        }
    }

    /// Avalia no mundo da página; com `context`, no isolado.
    fn eval(&self, t: &Tab, code: &str, context: Option<i64>) -> Result<Value> {
        let mut p = json!({"expression": code, "returnByValue": true, "awaitPromise": true, "userGesture": true});
        if let Some(c) = context {
            p["contextId"] = json!(c);
        }
        value_of(self.cdp(t, "Runtime.evaluate", p)?)
    }

    // --- eventos da página: rodam na thread da interface, então nunca esperam nada ---

    pub fn on_event(&self, id: &str, method: &str, p: &Value) {
        let Ok(t) = self.tab(id) else { return };
        let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let main = |v: &Value| s(v) == *t.frame.lock().unwrap();
        let place = |url: &Value, line: &Value| match url.as_str() {
            Some(u) if !u.is_empty() => format!("  ({u}:{})", line.as_i64().unwrap_or(0) + 1),
            _ => String::new(),
        };
        match method {
            "title" => self.update(&t, |st| st.title = s(&p["title"])),
            "Page.frameNavigated" if p["frame"]["parentId"].is_null() => {
                let f = &p["frame"];
                *t.frame.lock().unwrap() = s(&f["id"]);
                let url = if f["unreachableUrl"].is_string() { s(&f["unreachableUrl"]) } else { s(&f["url"]) };
                self.update(&t, |st| st.url = url);
            }
            "Page.navigatedWithinDocument" if main(&p["frameId"]) => self.update(&t, |st| st.url = s(&p["url"])),
            "Page.frameStartedLoading" if main(&p["frameId"]) => self.update(&t, |st| st.loading = true),
            "Page.frameStoppedLoading" if main(&p["frameId"]) => self.update(&t, |st| st.loading = false),
            "Page.javascriptDialogOpening" => {
                let text = format!(
                    "a página abriu um aviso ({}): \"{}\". Responda com browser_dialog",
                    s(&p["type"]),
                    s(&p["message"])
                );
                self.log(&t, "log", false, text.clone());
                *t.dialog.lock().unwrap() = Some(text);
            }
            "Page.javascriptDialogClosed" => *t.dialog.lock().unwrap() = None,
            "Runtime.consoleAPICalled" => {
                let (kind, bad) = match p["type"].as_str().unwrap_or_default() {
                    "error" | "assert" => ("error", true),
                    "warning" => ("warn", false),
                    _ => ("log", false),
                };
                let text: Vec<String> = p["args"].as_array().into_iter().flatten().map(show_arg).collect();
                let f = &p["stackTrace"]["callFrames"][0];
                self.log(&t, kind, bad, text.join(" ") + &place(&f["url"], &f["lineNumber"]));
            }
            "Runtime.exceptionThrown" => {
                let d = &p["exceptionDetails"];
                let text = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or_default();
                self.log(&t, "error", true, format!("{text}{}", place(&d["url"], &d["lineNumber"])));
            }
            // Os de rede já entram abaixo, com o endereço e o código.
            "Log.entryAdded" if p["entry"]["source"] != "network" => {
                let e = &p["entry"];
                let bad = e["level"] == "error";
                let kind = if bad { "error" } else { "warn" };
                self.log(&t, kind, bad, format!("{}{}", s(&e["text"]), place(&e["url"], &e["lineNumber"])));
            }
            "Network.requestWillBeSent" => {
                let mut r = t.requests.lock().unwrap();
                if r.len() > 1000 {
                    r.clear();
                }
                let line = format!("{} {}", s(&p["request"]["method"]), s(&p["request"]["url"]));
                r.insert(s(&p["requestId"]), line);
            }
            "Network.responseReceived" => {
                let status = p["response"]["status"].as_i64().unwrap_or(0);
                let line = t.requests.lock().unwrap().remove(&s(&p["requestId"]));
                let kept = ["Document", "XHR", "Fetch", "WebSocket", "EventSource"].iter().any(|k| p["type"] == *k);
                if kept || status >= 400 {
                    let line = line.unwrap_or_else(|| s(&p["response"]["url"]));
                    self.log(&t, "network", status >= 400, format!("{status} {line}"));
                }
            }
            "Network.loadingFailed" => {
                let line = t.requests.lock().unwrap().remove(&s(&p["requestId"]));
                if let Some(line) = line.filter(|_| p["canceled"] != true) {
                    let why = explain(p["errorText"].as_str().unwrap_or_default());
                    self.log(&t, "network", true, format!("FALHOU {line}: {why}"));
                }
            }
            _ => {}
        }
    }

    fn log(&self, t: &Tab, kind: &str, bad: bool, mut text: String) {
        cut(&mut text, MAX_LOG_TEXT);
        let mut logs = t.logs.lock().unwrap();
        if logs.len() >= MAX_LOGS {
            logs.pop_front();
        }
        logs.push_back(LogLine { at: crate::now_ms(), kind: kind.into(), bad, text });
        drop(logs);
        if bad {
            self.update(t, |s| s.errors += 1);
        }
    }
}

fn cut(text: &mut String, max: usize) {
    if let Some((i, _)) = text.char_indices().nth(max) {
        text.truncate(i);
        text.push('…');
    }
}

fn folder(data_dir: &Path, id: &str) -> PathBuf {
    data_dir.join("browser").join(id)
}

fn value_of(r: Value) -> Result<Value> {
    if let Some(d) = r.get("exceptionDetails") {
        let text = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("erro na página");
        // Sem a pilha: os erros de page.js já são frases para quem chamou.
        bail!("{}", text.lines().next().unwrap_or_default().trim_start_matches("Error: "));
    }
    Ok(r["result"]["value"].clone())
}

fn show_arg(a: &Value) -> String {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    if let Some(list) = a["preview"]["properties"].as_array() {
        let items: Vec<String> = list.iter().map(|p| format!("{}: {}", s(&p["name"]), s(&p["value"]))).collect();
        return format!("{{{}}}", items.join(", "));
    }
    match &a["value"] {
        Value::String(v) => v.clone(),
        Value::Null => a["description"].as_str().or(a["type"].as_str()).unwrap_or_default().into(),
        v => v.to_string(),
    }
}

fn explain(code: &str) -> String {
    let why = match code {
        "net::ERR_CONNECTION_REFUSED" => "não há nenhum servidor nesse endereço",
        "net::ERR_NAME_NOT_RESOLVED" => "esse endereço não existe",
        "net::ERR_INTERNET_DISCONNECTED" => "sem internet",
        "net::ERR_CONNECTION_TIMED_OUT" | "net::ERR_TIMED_OUT" => "o servidor demorou demais",
        other => return other.into(),
    };
    format!("{why} ({code})")
}

/// Aceita o que se digita numa barra de endereço, mas só páginas da web: nada de arquivos do computador.
pub fn normalize(text: &str) -> Result<String> {
    let t = text.trim();
    let lower = t.to_lowercase();
    if t == "about:blank" || lower.starts_with("http://") || lower.starts_with("https://") {
        return Ok(t.into());
    }
    let (head, rest) = t.split_once(':').unwrap_or((t, "0"));
    let port = rest.starts_with(|c: char| c.is_ascii_digit());
    if head.is_empty() || !port || t.contains(char::is_whitespace) || t.contains('\\') {
        bail!("\"{t}\" não é um endereço da web");
    }
    let scheme = if is_local(&format!("http://{t}")) { "http" } else { "https" };
    Ok(format!("{scheme}://{t}"))
}
