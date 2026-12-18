//! Fluxos do modo simples em repositórios de verdade.

use super::lines::*;
use super::versions::*;
use super::*;
use crate::workspace::{create, read_file, write_file};
use std::path::Path;

struct Repo {
    root: String,
}

impl Repo {
    fn new(dir: &Path) -> Repo {
        std::fs::create_dir_all(dir).unwrap();
        let root = dir.display().to_string();
        run(&root, &["init", "-q", "-b", "main"]).unwrap();
        Repo { root }.configured()
    }

    fn clone(from: &Path, dir: &Path) -> Repo {
        let root = dir.display().to_string();
        run(from.parent().unwrap().to_str().unwrap(), &["clone", "-q", from.to_str().unwrap(), &root]).unwrap();
        Repo { root }.configured()
    }

    fn configured(self) -> Repo {
        set_identity(&self.root, ("Teste", "teste@example.com")).unwrap();
        run(&self.root, &["config", "commit.gpgsign", "false"]).unwrap();
        run(&self.root, &["config", "core.autocrlf", "false"]).unwrap();
        self
    }

    fn put(&self, path: &str, text: &str) {
        if !Path::new(&self.root).join(path).exists() {
            create(&self.root, path, false).unwrap();
        }
        write_file(&self.root, path, text, None).unwrap();
    }

    fn text(&self, path: &str) -> String {
        read_file(&self.root, path).map(|f| f.text).unwrap_or("(não existe)".into())
    }

    fn save(&self, path: &str, text: &str) {
        self.put(path, text);
        save(&self.root, &[path.into()], &format!("muda {path}"), "").unwrap();
    }

    fn see(&self) -> Overview {
        overview(&self.root).unwrap()
    }

    fn kinds(&self) -> Vec<(String, String)> {
        self.see().changes.into_iter().map(|c| (c.path, c.kind)).collect()
    }
}

fn code<T>(r: Result<T>) -> String {
    let text = r.err().expect("devia falhar").to_string();
    text.trim_start_matches('@').split('|').next().unwrap().into()
}

fn all(o: &Overview) -> Vec<ChangeRef> {
    o.changes.iter().map(|c| ChangeRef { path: c.path.clone(), old_path: c.old_path.clone() }).collect()
}

#[test]
fn salva_so_o_marcado_e_desfaz() {
    let tmp = tempfile::tempdir().unwrap();
    let r = Repo::new(tmp.path());
    assert!(!r.see().has_versions);
    r.put("a.txt", "1");
    r.put("pasta/ação b.txt", "1");
    // O que um agente preparou com `git add` não entra se a caixa estiver desmarcada.
    run(&r.root, &["add", "-A"]).unwrap();
    save(&r.root, &["a.txt".into()], " Primeira ", "detalhe\nlinha 2").unwrap();
    assert_eq!(r.kinds(), [("pasta/ação b.txt".to_string(), "new".to_string())]);
    assert_eq!(r.see().can_undo.as_deref(), Some("Primeira"));
    assert_eq!(code(save(&r.root, &[], "x", "")), "NOTHING");
    assert_eq!(code(save(&r.root, &["a.txt".into()], " ", "")), "NO_TITLE");

    let m = undo(&r.root).unwrap();
    assert_eq!((m.title.as_str(), m.description.as_str()), ("Primeira", "detalhe\nlinha 2"));
    assert!(!r.see().has_versions);
    assert_eq!((r.see().changes.len(), r.text("a.txt")), (2, "1".into()));

    r.save("a.txt", "1");
    r.save("a.txt", "2");
    undo(&r.root).unwrap();
    assert_eq!((r.text("a.txt"), r.see().can_undo), ("2".into(), Some("muda a.txt".into())));
}

#[test]
fn descarta_com_copia_e_recupera() {
    let tmp = tempfile::tempdir().unwrap();
    let r = Repo::new(tmp.path());
    for p in ["muda.txt", "some.txt", "velho.txt"] {
        r.save(p, &format!("original de {p}, com texto bastante para o git notar\n"));
    }
    r.put("muda.txt", "trabalho de horas");
    r.put("novo.txt", "arquivo novo");
    std::fs::remove_file(Path::new(&r.root).join("some.txt")).unwrap();
    run(&r.root, &["mv", "velho.txt", "renomeado.txt"]).unwrap();
    let before = r.see();
    assert_eq!(before.changes.iter().find(|c| c.path == "renomeado.txt").unwrap().kind, "renamed");

    discard_safely(&r.root, &all(&before)).unwrap();
    assert!(r.see().changes.is_empty(), "{:?}", r.kinds());
    assert!(r.text("some.txt").starts_with("original") && r.text("velho.txt").starts_with("original"));

    let b = backups(&r.root).unwrap();
    assert_eq!(b.len(), 1);
    restore_backup(&r.root, &b[0].id).unwrap();
    assert_eq!((r.text("muda.txt").as_str(), r.text("novo.txt").as_str()), ("trabalho de horas", "arquivo novo"));
    assert_eq!((r.text("some.txt").as_str(), r.text("velho.txt").as_str()), ("(não existe)", "(não existe)"));
    assert!(r.text("renomeado.txt").starts_with("original"));
    assert!(backups(&r.root).unwrap().is_empty());

    // Recuperar por cima de outra alteração guarda uma cópia dela.
    discard_safely(&r.root, &[ChangeRef { path: "muda.txt".into(), old_path: None }]).unwrap();
    r.put("muda.txt", "outra coisa");
    let id = backups(&r.root).unwrap()[0].id.clone();
    restore_backup(&r.root, &id).unwrap();
    assert_eq!((r.text("muda.txt").as_str(), backups(&r.root).unwrap().len()), ("trabalho de horas", 1));

    // Antes da primeira versão também dá.
    let n = Repo::new(&tmp.path().join("outro"));
    n.put("x.txt", "x");
    discard_safely(&n.root, &all(&n.see())).unwrap();
    assert_eq!(n.text("x.txt"), "(não existe)");
    restore_backup(&n.root, &backups(&n.root).unwrap()[0].id).unwrap();
    assert_eq!(n.text("x.txt"), "x");
}

#[test]
fn guarda_historico_e_volta() {
    let tmp = tempfile::tempdir().unwrap();
    let r = Repo::new(tmp.path());
    r.save("a.txt", "1");
    r.save("b.txt", "b");
    r.save("a.txt", "2");
    let h = history(&r.root, 0).unwrap();
    assert_eq!((h.len(), h[0].sent, h[2].title.as_str()), (3, false, "muda a.txt"));
    assert_eq!(version_files(&r.root, &h[1].id).unwrap()[0].kind, "new");
    let d = version_diff(&r.root, &h[0].id, "a.txt", None).unwrap();
    assert_eq!((d.original.as_str(), d.modified.as_str()), ("1", "2"));

    r.put("a.txt", "3");
    assert_eq!(code(go_back(&r.root, &h[2].id)), "DIRTY");
    keep(&r.root).unwrap();
    assert_eq!(r.text("a.txt"), "2");
    go_back(&r.root, &h[2].id).unwrap();
    assert_eq!((r.text("a.txt").as_str(), r.text("b.txt").as_str()), ("1", "(não existe)"));
    assert_eq!(history(&r.root, 0).unwrap().len(), 4);
    assert_eq!(code(go_back(&r.root, &h[2].id)), "SAME_VERSION");
    assert_eq!(code(go_back(&r.root, "--hard")), "versão inválida");

    // O que foi guardado agora se choca: escolher o meu lado devolve o que estava guardado.
    let k = kept(&r.root).unwrap();
    assert_eq!(k[0].text, "Guardado em main");
    assert_eq!(code(restore_kept(&r.root, &k[0].id)), "CONFLICT");
    let c = conflicts(&r.root).unwrap();
    assert_eq!((c.source.as_str(), c.can_cancel, c.files.len()), ("kept", false, 1));
    assert_eq!(conflict_diff(&r.root, "a.txt").unwrap().original, "3");
    resolve_conflict(&r.root, "a.txt", "mine").unwrap();
    conclude(&r.root).unwrap();
    assert_eq!((r.text("a.txt").as_str(), r.kinds().len()), ("3", 1));
    assert!(kept(&r.root).unwrap().is_empty() && backups(&r.root).unwrap().len() == 1);
}

#[test]
fn sincroniza_e_resolve_conflitos() {
    let tmp = tempfile::tempdir().unwrap();
    let hub = tmp.path().join("hub.git");
    run(tmp.path().to_str().unwrap(), &["init", "-q", "--bare", "-b", "main", hub.to_str().unwrap()]).unwrap();
    let a = Repo::clone(&hub, &tmp.path().join("a"));
    a.save("um.txt", "base\n");
    a.save("dois.txt", "base\n");
    a.save("três.txt", "base\n");
    assert_eq!((a.see().to_send, a.see().published), (3, false));
    send(&a.root, &[]).unwrap();
    assert_eq!((a.see().to_send, a.see().published, a.see().can_undo), (0, true, None));
    assert_eq!(code(undo(&a.root)), "ALREADY_SENT");

    let b = Repo::clone(&hub, &tmp.path().join("b"));
    b.save("um.txt", "do b\n");
    b.save("dois.txt", "do b\n");
    std::fs::remove_file(tmp.path().join("b/três.txt")).unwrap();
    save(&b.root, &["três.txt".into()], "apaga", "").unwrap();
    send(&b.root, &[]).unwrap();

    a.save("um.txt", "do a\n");
    a.save("dois.txt", "do a\n");
    a.save("três.txt", "do a\n");
    a.put("solto.txt", "não salvo");
    assert_eq!(code(send(&a.root, &[])), "REJECTED");
    assert_eq!(code(update(&a.root, &[], false)), "CONFLICT");
    let c = conflicts(&a.root).unwrap();
    assert_eq!((c.source.as_str(), c.can_cancel, c.files.len()), ("github", true, 3));
    assert!(c.files.iter().any(|f| f.path == "três.txt" && f.has_mine && !f.has_other));
    assert_eq!(a.see().operation, "merge");
    assert_eq!(a.see().changes.iter().filter(|c| c.kind == "conflict").count(), 3);
    assert_eq!(code(save(&a.root, &["solto.txt".into()], "x", "")), "CONFLICT");

    cancel_join(&a.root).unwrap();
    assert_eq!((a.text("um.txt").as_str(), a.text("solto.txt").as_str(), a.see().to_receive), ("do a\n", "não salvo", 3));

    // Com rebase os lados do git se invertem, mas "minha" continua sendo a minha.
    assert_eq!(code(update(&a.root, &[], true)), "CONFLICT");
    assert_eq!(conflict_diff(&a.root, "um.txt").unwrap().original, "do a\n");
    cancel_join(&a.root).unwrap();
    assert_eq!((a.text("um.txt").as_str(), a.text("solto.txt").as_str()), ("do a\n", "não salvo"));

    assert_eq!(code(update(&a.root, &[], false)), "CONFLICT");
    resolve_conflict(&a.root, "um.txt", "mine").unwrap();
    assert_eq!(code(resolve_conflict(&a.root, "dois.txt", "manual")), "MARKERS");
    assert_eq!(code(conclude(&a.root)), "CONFLICT");
    a.put("dois.txt", "dos dois\n");
    resolve_conflict(&a.root, "dois.txt", "manual").unwrap();
    resolve_conflict(&a.root, "três.txt", "other").unwrap();
    conclude(&a.root).unwrap();
    assert_eq!((a.text("um.txt").as_str(), a.text("dois.txt").as_str()), ("do a\n", "dos dois\n"));
    assert_eq!((a.text("três.txt").as_str(), a.text("solto.txt").as_str()), ("(não existe)", "não salvo"));
    send(&a.root, &[]).unwrap();

    // Alterações não salvas que se chocam com as novidades.
    b.put("um.txt", "b sem salvar\n");
    assert_eq!(code(update(&b.root, &[], false)), "CONFLICT");
    assert_eq!(conflicts(&b.root).unwrap().source, "kept");
    resolve_conflict(&b.root, "um.txt", "mine").unwrap();
    conclude(&b.root).unwrap();
    assert_eq!((b.text("um.txt").as_str(), b.text("dois.txt").as_str()), ("b sem salvar\n", "dos dois\n"));
    assert!(kept(&b.root).unwrap().is_empty());
}

#[test]
fn linhas_de_trabalho() {
    assert_eq!(line_name("  Tela de Login — versão 2! "), "tela-de-login-versao-2");
    assert_eq!(line_name("../x"), "x");
    let tmp = tempfile::tempdir().unwrap();
    let r = Repo::new(tmp.path());
    r.save("a.txt", "1\n");
    r.put("a.txt", "2\n");
    assert_eq!(change_line(&r.root, "Nova Ideia", true, true).unwrap(), "nova-ideia");
    assert_eq!((r.text("a.txt").as_str(), kept(&r.root).unwrap().len()), ("1\n", 1));
    r.save("a.txt", "ideia\n");
    r.put("a.txt", "não salvo\n");
    assert_eq!(code(change_line(&r.root, "main", false, false)), "OVERWRITE");
    discard_safely(&r.root, &all(&r.see())).unwrap();
    change_line(&r.root, "main", false, false).unwrap();
    r.save("a.txt", "principal\n");
    assert_eq!(code(delete_line(&r.root, "nova-ideia", false)), "NOT_MERGED");
    assert_eq!(code(join(&r.root, "nova-ideia")), "CONFLICT");
    let c = conflicts(&r.root).unwrap();
    assert_eq!((c.source.as_str(), c.name.as_str()), ("line", "nova-ideia"));
    resolve_conflict(&r.root, "a.txt", "other").unwrap();
    conclude(&r.root).unwrap();
    assert_eq!(r.text("a.txt"), "ideia\n");
    assert_eq!(code(change_line(&r.root, "nova ideia", true, false)), "LINE_EXISTS");
    delete_line(&r.root, "nova-ideia", false).unwrap();
}

#[test]
fn imagem_binario_e_preparar_pasta() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_str().unwrap();
    std::fs::write(tmp.path().join("foto.png"), [1u8, 0, 2]).unwrap();
    std::fs::write(tmp.path().join("dado.bin"), [1u8, 0, 2]).unwrap();
    std::fs::write(tmp.path().join(".env"), "SENHA=1").unwrap();
    prepare(root, ("Ana", "ana@example.com")).unwrap();
    let files: Vec<String> = version_files(root, &history(root, 0).unwrap()[0].id).unwrap().into_iter().map(|c| c.path).collect();
    assert!(files.contains(&"foto.png".into()) && !files.contains(&".env".into()), "{files:?}");
    let d = change_diff(root, "foto.png", None).unwrap();
    assert!(d.image && d.original.starts_with("data:image/png;base64,") && d.original == d.modified);
    assert_eq!(code(change_diff(root, "dado.bin", None)), "BINARY");
}
