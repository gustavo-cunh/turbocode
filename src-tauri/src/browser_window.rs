//! A janela nativa do navegador embutido: um WebView2 próprio, filho da janela do app. Não passa pelo Tauri, então
//! as páginas não têm como chamar os comandos dele. Tudo do WebView2 vive na thread da interface.

use anyhow::{anyhow, Result};
use core_lib::browser::{Engine, Rect, EVENTS};
use core_lib::Core;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use tauri::{AppHandle, Manager};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use webview2_com::{
    take_pwstr, CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
};
use windows_core::{HSTRING, PWSTR};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewExtWindows};

/// Longe de qualquer monitor: a página continua viva para os agentes, sem aparecer.
const AWAY: i32 = -30_000;

struct View {
    web: WebView,
    _context: WebContext,
    resting: bool,
}

thread_local! {
    static VIEWS: RefCell<HashMap<String, View>> = RefCell::default();
}

pub struct Native(pub AppHandle);

/// Fecha tudo enquanto a janela ainda existe, para os cookies irem ao disco.
pub fn close_all() {
    let all = VIEWS.with(|v| std::mem::take(&mut *v.borrow_mut()));
    drop(all);
}

impl Native {
    fn run(&self, f: impl FnOnce() + Send + 'static) {
        let _ = self.0.run_on_main_thread(f);
    }
    fn with(&self, id: &str, f: impl FnOnce(&mut View) + Send + 'static) {
        let id = id.to_string();
        self.run(move || VIEWS.with(|v| v.borrow_mut().get_mut(&id).map(f)).unwrap_or_default());
    }
}

impl Engine for Native {
    fn create(&self, id: &str, data_dir: &Path) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let (app, key, dir) = (self.0.clone(), id.to_string(), data_dir.to_path_buf());
        self.run(move || {
            let made = build(&app, &key, dir).map(|view| {
                VIEWS.with(|v| v.borrow_mut().insert(key, view));
            });
            let _ = tx.send(made);
        });
        rx.recv().map_err(|_| anyhow!("o app está fechando"))?
    }

    fn call(&self, id: &str, method: &str, params: Value, reply: Sender<Result<Value>>) {
        let (method, params) = (method.to_string(), params.to_string());
        // Sem a janela, `reply` é descartado e quem espera fica sabendo.
        let id = id.to_string();
        self.run(move || {
            // Fora do empréstimo: a chamada pode entregar eventos na hora.
            let Some(web) = VIEWS.with(|v| v.borrow().get(&id).map(|v| v.web.webview())) else { return };
            let failed = reply.clone();
            let name = method.clone();
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |code, answer| {
                let _ = reply.send(match code {
                    Ok(()) => Ok(serde_json::from_str(&answer).unwrap_or(Value::Null)),
                    Err(e) => Err(anyhow!("{name}: {}", refusal(&answer).unwrap_or_else(|| e.message()))),
                });
                Ok(())
            }));
            let sent = unsafe { web.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &done) };
            if let Err(e) = sent {
                let _ = failed.send(Err(anyhow!("o navegador não respondeu: {}", e.message())));
            }
        });
    }

    fn place(&self, id: &str, rect: Option<Rect>, size: (i32, i32), resting: bool) {
        self.with(id, move |v| {
            let r = rect.unwrap_or(Rect { x: AWAY, y: 0, width: size.0, height: size.1 });
            let _ = v.web.set_bounds(wry::Rect {
                position: PhysicalPosition::new(r.x, r.y).into(),
                size: PhysicalSize::new(r.width, r.height).into(),
            });
            if v.resting != resting {
                v.resting = resting;
                let _ = v.web.set_visible(!resting);
            }
        });
    }

    fn devtools(&self, id: &str) {
        self.with(id, |v| unsafe {
            let _ = v.web.webview().OpenDevToolsWindow();
        });
    }

    fn close(&self, id: &str) {
        let id = id.to_string();
        self.run(move || {
            let view = VIEWS.with(|v| v.borrow_mut().remove(&id));
            drop(view);
        });
    }
}

/// O motivo que o protocolo dá quando recusa um pedido.
fn refusal(answer: &str) -> Option<String> {
    let v: Value = serde_json::from_str(answer).ok()?;
    v["message"].as_str().or(v["error"]["message"].as_str()).map(String::from)
}

fn build(app: &AppHandle, id: &str, data_dir: PathBuf) -> Result<View> {
    // Estas variáveis são da janela do app: aqui misturariam os dados dos projetos ou abririam uma porta de depuração.
    for var in ["WEBVIEW2_USER_DATA_FOLDER", "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] {
        std::env::remove_var(var);
    }
    let window = app.get_webview_window("main").ok_or_else(|| anyhow!("a janela do app não está aberta"))?;
    let core = app.state::<Arc<Core>>().inner().clone();
    let mut context = WebContext::new(Some(data_dir));
    let (titles, key) = (core.clone(), id.to_string());
    let (popups, popup_id) = (app.clone(), id.to_string());
    let web = WebViewBuilder::new_with_web_context(&mut context)
        .with_url("about:blank")
        .with_focused(false)
        .with_devtools(true)
        .with_bounds(wry::Rect { position: PhysicalPosition::new(AWAY, 0).into(), size: PhysicalSize::new(1280, 800).into() })
        .with_document_title_changed_handler(move |title| titles.browser.on_event(&key, "title", &json!({"title": title})))
        .with_new_window_req_handler(move |url, features| {
            // Janelinha com tamanho próprio é o login de outro serviço, que precisa falar com a página que a abriu.
            if features.size.is_some() {
                return NewWindowResponse::Allow;
            }
            let (app, id) = (popups.clone(), popup_id.clone());
            std::thread::spawn(move || {
                let core = app.state::<Arc<Core>>().inner().clone();
                let _ = core.browser.open(&id, &core.data_dir, &url);
            });
            NewWindowResponse::Deny
        })
        .build_as_child(&window)?;
    listen(&web.webview(), core, id)?;
    Ok(View { web, _context: context, resting: false })
}

fn listen(web: &ICoreWebView2, core: Arc<Core>, id: &str) -> Result<()> {
    for &name in EVENTS {
        let (core, id) = (core.clone(), id.to_string());
        let heard = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut text = PWSTR::null();
                unsafe { args.ParameterObjectAsJson(&mut text)? };
                let value = serde_json::from_str(&take_pwstr(text)).unwrap_or(Value::Null);
                core.browser.on_event(&id, name, &value);
            }
            Ok(())
        }));
        let mut token = 0;
        unsafe { web.GetDevToolsProtocolEventReceiver(&HSTRING::from(name))?.add_DevToolsProtocolEventReceived(&heard, &mut token)? };
    }
    Ok(())
}
