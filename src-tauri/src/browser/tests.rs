use super::tools::device;
use super::*;

/// Responde como uma página parada: o suficiente para as regras que não dependem de um navegador de verdade.
struct Fake(Arc<Mutex<Vec<String>>>);

impl Engine for Fake {
    fn create(&self, _: &str, _: &Path) -> Result<()> {
        Ok(())
    }
    fn call(&self, _: &str, method: &str, params: Value, reply: mpsc::Sender<Result<Value>>) {
        self.0.lock().unwrap().push(format!("{method} {params}"));
        let r = match method {
            "Page.navigate" if params["url"] == "http://localhost:1/" => json!({"errorText": "net::ERR_CONNECTION_REFUSED"}),
            "Page.createIsolatedWorld" => json!({"executionContextId": 1}),
            "Runtime.evaluate" if params["expression"] == "typeof __tc" => json!({"result": {"value": "undefined"}}),
            "Runtime.evaluate" => json!({"result": {"value": "ok"}}),
            _ => json!({}),
        };
        let _ = reply.send(Ok(r));
    }
    fn place(&self, _: &str, _: Option<Rect>, _: (i32, i32), _: bool) {}
    fn devtools(&self, _: &str) {}
    fn close(&self, _: &str) {}
}

fn browser() -> (Browser, Arc<Mutex<Vec<String>>>) {
    let (b, calls) = (Browser::default(), Arc::new(Mutex::new(vec![])));
    b.set_engine(Box::new(Fake(calls.clone())));
    (b, calls)
}

fn run(b: &Browser, allow: bool, name: &str, args: Value) -> Result<String> {
    let ask = Ask {
        id: "p",
        data_dir: Path::new("C:\\x"),
        agent: "Ana",
        allow: &|site| if allow { Ok(()) } else { bail!("recusado: {site}") },
        file: &|_| bail!("sem arquivo"),
    };
    b.tool(&ask, name, &args)
}

#[test]
fn enderecos() {
    for (text, url) in [
        ("localhost:5173", "http://localhost:5173"), ("127.0.0.1:80/a?b=c:d", "http://127.0.0.1:80/a?b=c:d"),
        ("exemplo.com", "https://exemplo.com"), (" HTTP://x.com ", "HTTP://x.com"), ("about:blank", "about:blank"),
    ] {
        assert_eq!(normalize(text).unwrap(), url);
    }
    for bad in ["", "file:///C:/Users", "javascript:alert(1)", "edge://settings", "C:\\x", "duas palavras", "data:text/html,x"] {
        assert!(normalize(bad).is_err(), "{bad}");
    }
    for yes in ["http://localhost:3000/x", "http://app.localhost", "https://127.0.0.1", "http://[::1]:80/", "about:blank"] {
        assert!(is_local(yes), "{yes}");
    }
    for no in ["https://localhost.evil.com", "http://localhost@evil.com/", "http://evil.com/localhost", "http://192.168.0.2", "http://evil.com\\@localhost"] {
        assert!(!is_local(no), "{no}");
    }
}

#[test]
fn site_de_fora_precisa_de_permissao() {
    let (b, calls) = browser();
    assert!(run(&b, false, "browser_open", json!({"url": "exemplo.com"})).unwrap_err().to_string().contains("exemplo.com"));
    assert!(calls.lock().unwrap().is_empty(), "nada foi aberto");
    run(&b, false, "browser_open", json!({"url": "localhost:3000"})).unwrap();
    run(&b, false, "browser_snapshot", json!({})).unwrap();
    // A página levou a outro site: até olhar precisa de permissão.
    b.on_event("p", "Page.frameNavigated", &json!({"frame": {"id": "f", "url": "https://banco.com/conta"}}));
    for tool in ["browser_snapshot", "browser_screenshot", "browser_logs", "browser_eval"] {
        assert!(run(&b, false, tool, json!({"code": "1"})).is_err(), "{tool}");
    }
    run(&b, true, "browser_snapshot", json!({})).unwrap();
}

#[test]
fn registro_separa_erros_e_rede() {
    let (b, _) = browser();
    run(&b, false, "browser_open", json!({"url": "localhost:3000"})).unwrap();
    let ev = |m: &str, p: Value| b.on_event("p", m, &p);
    ev("Runtime.consoleAPICalled", json!({"type": "log", "args": [{"value": "oi"}, {"value": 2}]}));
    ev("Runtime.exceptionThrown", json!({"exceptionDetails": {"exception": {"description": "TypeError: x"}, "url": "http://a/b.js", "lineNumber": 4}}));
    for (id, status) in [("1", 200), ("2", 500)] {
        ev("Network.requestWillBeSent", json!({"requestId": id, "request": {"method": "POST", "url": "http://a/api"}}));
        ev("Network.responseReceived", json!({"requestId": id, "type": "Fetch", "response": {"status": status}}));
    }
    ev("Network.requestWillBeSent", json!({"requestId": "3", "request": {"method": "GET", "url": "http://a/x"}}));
    ev("Network.loadingFailed", json!({"requestId": "3", "errorText": "net::ERR_CONNECTION_REFUSED"}));
    assert_eq!(b.state("p").unwrap().errors, 3);
    let logs = |kind: &str| run(&b, false, "browser_logs", json!({"kind": kind})).unwrap();
    assert_eq!(logs("console"), "log: oi 2\n✗ error: TypeError: x  (http://a/b.js:5)");
    assert!(logs("network").contains("network: 200 POST http://a/api\n✗ network: 500 POST http://a/api"));
    assert!(!logs("errors").contains("200") && logs("errors").contains("não há nenhum servidor"));
    run(&b, false, "browser_logs", json!({"clear": true})).unwrap();
    assert_eq!((logs(""), b.state("p").unwrap().errors), ("Nada registrado.".into(), 0));
}

#[test]
fn falhas_sao_explicadas() {
    let (b, _) = browser();
    assert!(run(&b, false, "browser_click", json!({"ref": 1})).unwrap_err().to_string().contains("browser_open"));
    let e = run(&b, false, "browser_open", json!({"url": "http://localhost:1/"})).unwrap_err().to_string();
    assert!(e.contains("nenhum servidor"), "{e}");
    assert!(!b.state("p").unwrap().loading);
    // Referência de uma página que já não é a mesma.
    assert!(run(&b, false, "browser_click", json!({"ref": 1})).unwrap_err().to_string().contains("peça outro"));
    assert!(run(&b, false, "browser_click", json!({})).unwrap_err().to_string().contains("falta ref"));
    assert!(run(&b, false, "browser_go", json!({"to": "lá"})).is_err());
    assert_eq!(b.state("p").unwrap().agent, "");
}

#[test]
fn aparelhos() {
    let (b, calls) = browser();
    run(&b, false, "browser_open", json!({"url": "localhost:3000", "device": "celular"})).unwrap();
    assert_eq!(b.state("p").unwrap().device, device("celular", 0, 0).unwrap());
    let last = |m: &str| calls.lock().unwrap().iter().rev().find(|c| c.starts_with(m)).cloned().unwrap();
    assert!(last("Emulation.setDeviceMetricsOverride").contains("\"width\":390"));
    assert!(last("Emulation.setUserAgentOverride").contains("Mobile"));
    b.place("p", Some(Rect { x: 0, y: 0, width: 195, height: 422 }), 0.5).unwrap();
    assert!(last("Emulation.setDeviceMetricsOverride").contains("\"scale\":0.5"));
    run(&b, false, "browser_device", json!({"width": 1440, "height": 900})).unwrap();
    assert!(!b.state("p").unwrap().device.mobile);
    assert!(run(&b, false, "browser_device", json!({"width": 99999, "height": 900})).is_err());
    assert!(run(&b, false, "browser_open", json!({"url": "localhost:3000", "device": "geladeira"})).is_err());
}
