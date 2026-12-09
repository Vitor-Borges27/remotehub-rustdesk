// RemoteHub — mudanças próprias do build do RemoteHub sobre o RustDesk 1.5.3.
//
// Este arquivo é parte de um trabalho derivado do RustDesk (https://github.com/rustdesk/rustdesk),
// distribuído sob a GNU Affero General Public License v3.0 (ver LICENSE na raiz).
// Modificado pelo RemoteHub em 2026-12-09. Mudanças: avisos da máquina controlada assinados com a
// chave da máquina, servidor do RemoteHub como padrão, aviso de conexão sempre visível, modo
// privacidade bloqueado e atualização automática desligada. Lista completa em REMOTEHUB.md.
//
// O que este módulo faz:
//
// 1. `init()` (chamado no começo de `load_custom_client`, em toda entrada do programa):
//    - travas (OVERWRITE_SETTINGS, ninguém muda: nem o usuário, nem a strategy, nem `--option`):
//      servidor do RemoteHub (ID, relay, api-server e chave pública do hbbs; decisão do dono em
//      09/12/2026: quem está na máquina não consegue desviar os avisos assinados para outro
//      servidor; trocar de servidor = build novo), `allow-hide-cm = N` (aviso de conexão SEMPRE
//      visível), `enable-privacy-mode = N`, `allow-auto-update = N`; e `enable-check-update = N`
//      nas opções locais.
//
// 2. `cabecalhos_aviso()` / `com_cabecalhos_proxy()` (ganchos em `post_request_` e
//    `tcp_proxy_request`, src/common.rs): assinatura HMAC-SHA256 dos avisos da máquina
//    (heartbeat, sysinfo, auditoria), protocolo v1 do RemoteHub (docs/a2-protocolo-assinatura.md
//    no repositório do RemoteHub; referência no código: api/src/rustdesk/assinaturaAviso.js).
//    A chave (32 bytes, 64 hex) vem do arquivo que o agente grava com ACL SYSTEM + Administradores.
//    Sem chave, ou chave fora do formato, o aviso sai sem assinatura (a API decide). A chave nunca
//    vai para log, erro nem IPC.
//
// O aviso de conexão NÃO pode ser escondido neste build (regra do RemoteHub: é suporte, não
// vigilância). Não remova nem enfraqueça as travas daqui, de src/ipc.rs e de src/hbbs_http/sync.rs.

use hbb_common::{
    config::{self, Config},
    log,
    rand::{rngs::OsRng, RngCore},
    rendezvous_proto::HeaderEntry,
};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Modo privacidade (apagar a tela de quem está na máquina) bloqueado no lado controlado.
pub const PRIVACIDADE_BLOQUEADA: bool = true;
/// Sem atualização automática nem consulta de versão à RustDesk: a versão é fixada pelo agente.
pub const SEM_ATUALIZACAO: bool = true;

// ─── servidor do RemoteHub (valores públicos por desenho) ─────────────────────────────────────
// Iguais, byte a byte, aos que o agente grava (RUSTDESK_SERVIDOR_ID/RELAY e AGENTE_API_BASE + /rd
// do .env de produção), para a rotina do agente não ver diferença a corrigir.
const SERVIDOR_ID: &str = "rd-remotehub.selectoperadora.com.br:21116";
const SERVIDOR_RELAY: &str = "rd-remotehub.selectoperadora.com.br:21117";
const API_SERVER: &str = "https://remotehub.selectoperadora.com.br/rd";
/// Chave PÚBLICA do hbbs (id_ed25519.pub). Não é segredo.
const CHAVE_PUBLICA_HBBS: &str = "1xsB0tpdx1QfAWjDPoUvMKqPiQs61CX3G3rNSzv7BHA=";

/// Guarda devolvida por `init()`: reaplica as travas ao sair de `load_custom_client`, depois de
/// um eventual `custom.txt`, para que nada carregado ali religue o que é travado aqui.
pub struct Travas;

impl Drop for Travas {
    fn drop(&mut self) {
        aplicar_travas();
    }
}

/// Servidor do RemoteHub, TRAVADO (OVERWRITE_SETTINGS): nem a tela do RustDesk, nem `--option`,
/// nem a strategy desviam os avisos assinados para outro servidor.
const SERVIDOR: &[(&str, &str)] = &[
    ("custom-rendezvous-server", SERVIDOR_ID),
    ("relay-server", SERVIDOR_RELAY),
    ("api-server", API_SERVER),
    ("key", CHAVE_PUBLICA_HBBS),
];

/// Travas (OVERWRITE_SETTINGS): valem por cima da configuração salva, da strategy e de `--option`.
const TRAVAS: &[(&str, &str)] = &[
    // Aviso de conexão SEMPRE visível (nunca esconder a janela de conexão).
    ("allow-hide-cm", "N"),
    // Modo privacidade desligado (a pessoa na máquina sempre vê o que acontece na tela).
    ("enable-privacy-mode", "N"),
    // Atualização automática desligada (a versão é fixada pelo agente).
    ("allow-auto-update", "N"),
];

/// Travas das opções locais (OVERWRITE_LOCAL_SETTINGS).
const TRAVAS_LOCAIS: &[(&str, &str)] = &[
    // Sem consulta de versão nova à RustDesk.
    ("enable-check-update", "N"),
];

/// Servidor + travas. Chamado no começo de `load_custom_client` (todas as entradas).
#[must_use]
pub fn init() -> Travas {
    aplicar_travas();
    Travas
}

fn aplicar_travas() {
    {
        let mut travas = config::OVERWRITE_SETTINGS.write().unwrap();
        for (k, v) in SERVIDOR.iter().chain(TRAVAS) {
            travas.insert((*k).to_owned(), (*v).to_owned());
        }
    }
    let mut locais = config::OVERWRITE_LOCAL_SETTINGS.write().unwrap();
    for (k, v) in TRAVAS_LOCAIS {
        locais.insert((*k).to_owned(), (*v).to_owned());
    }
}

// ─── assinatura dos avisos (protocolo v1) ─────────────────────────────────────────────────────

const VERSAO: &str = "v1";
const CAB_HORA: &str = "X-RemoteHub-Hora";
const CAB_NONCE: &str = "X-RemoteHub-Nonce";
const CAB_ASSINATURA: &str = "X-RemoteHub-Assinatura";

/// Caminhos (depois do api-server) que a máquina controlada assina. O resto (login, `ab/*`,
/// `currentUser`... do lado do técnico) não assina.
const AVISOS: &[&str] = &[
    "/api/heartbeat",
    "/api/sysinfo",
    "/api/audit/conn",
    "/api/audit/file",
    "/api/audit/alarm",
];

/// No máximo uma consulta ao arquivo da chave a cada CONFERIR (o heartbeat vai a cada 3 s com
/// conexão aberta). Relê o conteúdo quando muda a data/tamanho, ou a cada RELER de qualquer jeito.
const CONFERIR: Duration = Duration::from_secs(30);
const RELER: Duration = Duration::from_secs(10 * 60);
/// Arquivo com mais que isto não é a chave (64 hex + quebra de linha).
const TAMANHO_MAX: u64 = 128;

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Situacao {
    Carregada,
    Ausente,
    Invalida,
}

struct Cache {
    conferido_em: Instant,
    lido_em: Instant,
    marca: Option<(Option<SystemTime>, u64)>,
    chave: Option<[u8; 32]>,
    situacao: Situacao,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// `C:\ProgramData\RemoteHub\aviso.chave` (pasta do agente; ACL só SYSTEM + Administradores).
/// Só Windows nesta versão: no Linux o `--server` roda como o usuário logado e não lê a chave.
fn arquivo_chave() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let base = std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Some(base.join("RemoteHub").join("aviso.chave"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Conteúdo do arquivo → chave. Só 64 caracteres hex (maiúsculos ou minúsculos); espaço ou
/// quebra de linha no fim são tolerados. Qualquer outra coisa → None.
fn chave_de_texto(texto: &[u8]) -> Option<[u8; 32]> {
    let mut fim = texto.len();
    while fim > 0 && texto[fim - 1].is_ascii_whitespace() {
        fim -= 1;
    }
    let hex_txt = &texto[..fim];
    if hex_txt.len() != 64 || !hex_txt.iter().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut chave = [0u8; 32];
    hex::decode_to_slice(hex_txt, &mut chave).ok()?;
    Some(chave)
}

fn registrar(situacao: Situacao, anterior: Option<Situacao>) {
    if anterior == Some(situacao) {
        return;
    }
    // Nunca o conteúdo: só a situação.
    match situacao {
        Situacao::Carregada => log::info!("RemoteHub: chave de assinatura carregada"),
        Situacao::Ausente => log::warn!("RemoteHub: chave de assinatura ausente; avisos sem assinatura"),
        Situacao::Invalida => log::warn!("RemoteHub: chave de assinatura inválida; avisos sem assinatura"),
    }
}

/// Chave atual (cache em memória; ver CONFERIR/RELER).
fn chave() -> Option<[u8; 32]> {
    let caminho = arquivo_chave()?;
    let mut guarda = CACHE.lock().unwrap();
    let agora = Instant::now();
    if let Some(c) = guarda.as_ref() {
        if agora.duration_since(c.conferido_em) < CONFERIR {
            return c.chave;
        }
    }
    let marca = std::fs::metadata(&caminho)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| (m.modified().ok(), m.len()));
    let anterior = guarda.as_ref().map(|c| c.situacao);
    if let Some(c) = guarda.as_mut() {
        if c.marca.is_some() && c.marca == marca && agora.duration_since(c.lido_em) < RELER {
            c.conferido_em = agora;
            return c.chave;
        }
    }
    let (chave, situacao) = match marca {
        None => (None, Situacao::Ausente),
        Some((_, tamanho)) if tamanho > TAMANHO_MAX => (None, Situacao::Invalida),
        Some(_) => match std::fs::read(&caminho) {
            Ok(texto) => match chave_de_texto(&texto) {
                Some(k) => (Some(k), Situacao::Carregada),
                None => (None, Situacao::Invalida),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, Situacao::Ausente),
            Err(_) => (None, Situacao::Invalida),
        },
    };
    registrar(situacao, anterior);
    *guarda = Some(Cache {
        conferido_em: agora,
        lido_em: agora,
        marca,
        chave,
        situacao,
    });
    chave
}

fn hex_minusculo(bytes: &[u8]) -> String {
    hex::encode(bytes) // o crate hex já gera minúsculo
}

/// Valor do cabeçalho X-RemoteHub-Assinatura (`v1=<hmac hex>`). Função pura (é o que o teste
/// do vetor confere).
pub fn assinar(
    chave: &[u8; 32],
    metodo: &str,
    caminho: &str,
    hora: &str,
    nonce: &str,
    corpo: &[u8],
) -> String {
    let canonica = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        VERSAO,
        metodo.to_ascii_uppercase(),
        caminho,
        hora,
        nonce,
        hex_minusculo(&Sha256::digest(corpo)),
    );
    let mut mac = <HmacSha256 as Mac>::new_from_slice(chave).expect("HMAC aceita chave de qualquer tamanho");
    mac.update(canonica.as_bytes());
    format!("{}={}", VERSAO, hex_minusculo(&mac.finalize().into_bytes()))
}

/// Caminho a assinar, se `url` for um aviso da máquina para o api-server `api`: `url` tem de ser
/// exatamente `api` + um dos AVISOS (sem query). Devolve o caminho da URL como vai no fio
/// (ex.: `/rd/api/heartbeat`).
fn caminho_assinavel(url: &str, api: &str) -> Option<String> {
    if api.is_empty() {
        return None;
    }
    let resto = url.strip_prefix(api)?;
    if !AVISOS.contains(&resto) {
        return None;
    }
    let u = url::Url::parse(url).ok()?;
    if u.query().is_some() || u.fragment().is_some() {
        return None;
    }
    Some(u.path().to_owned())
}

/// Os três cabeçalhos do protocolo, ou vazio se este pedido não é um aviso da máquina para o
/// api-server configurado, ou se não há chave. Cada chamada gera hora e nonce novos (cada
/// tentativa/repetição do RustDesk é assinada de novo).
pub fn cabecalhos_aviso(metodo: &str, url: &str, corpo: &[u8]) -> Vec<(&'static str, String)> {
    if !metodo.eq_ignore_ascii_case("POST") {
        return Vec::new();
    }
    let api = crate::common::get_api_server(
        Config::get_option("api-server"),
        Config::get_option("custom-rendezvous-server"),
    );
    let Some(caminho) = caminho_assinavel(url, &api) else {
        return Vec::new();
    };
    let Some(chave) = chave() else {
        return Vec::new();
    };
    let Ok(agora) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return Vec::new();
    };
    let hora = agora.as_secs().to_string();
    let mut n = [0u8; 16];
    OsRng.fill_bytes(&mut n);
    let nonce = hex_minusculo(&n);
    let assinatura = assinar(&chave, metodo, &caminho, &hora, &nonce, corpo);
    vec![
        (CAB_HORA, hora),
        (CAB_NONCE, nonce),
        (CAB_ASSINATURA, assinatura),
    ]
}

/// Mesmo que `cabecalhos_aviso`, para o pedido pela reserva do hbbs (`tcp_proxy_request`).
pub fn com_cabecalhos_proxy(
    metodo: &str,
    url: &str,
    corpo: &[u8],
    mut cabecalhos: Vec<HeaderEntry>,
) -> Vec<HeaderEntry> {
    cabecalhos.extend(
        cabecalhos_aviso(metodo, url, corpo)
            .into_iter()
            .map(|(k, v)| HeaderEntry {
                name: k.to_owned(),
                value: v,
                ..Default::default()
            }),
    );
    cabecalhos
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAVE_VETOR: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    const CORPO_VETOR: &str = r#"{"id":"123456789","uuid":"MDAwMDAwMDAtMDAwMC00MDAwLTgwMDAtMDAwMTIzNDU2Nzg5","ver":1,"modified_at":0}"#;

    #[test]
    fn vetor_do_protocolo() {
        let chave = chave_de_texto(CHAVE_VETOR.as_bytes()).unwrap();
        assert_eq!(
            hex_minusculo(&Sha256::digest(CORPO_VETOR.as_bytes())),
            "e012d8a221224c1bbe6d5469e28c892d0034ff749fa9b6c72ed9af431994add5"
        );
        assert_eq!(
            assinar(
                &chave,
                "POST",
                "/rd/api/heartbeat",
                "1765300000",
                "00112233445566778899aabbccddeeff",
                CORPO_VETOR.as_bytes(),
            ),
            "v1=5d410bb10782c0b10895baa4d79a8288030efe507af5d9b34afed65d75e3005e"
        );
        // método em minúsculas vira maiúsculas na string canônica
        assert_eq!(
            assinar(&chave, "post", "/rd/api/heartbeat", "1765300000", "00112233445566778899aabbccddeeff", CORPO_VETOR.as_bytes()),
            "v1=5d410bb10782c0b10895baa4d79a8288030efe507af5d9b34afed65d75e3005e"
        );
    }

    #[test]
    fn corpo_vazio_usa_sha_de_zero_bytes() {
        assert_eq!(
            hex_minusculo(&Sha256::digest(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn formato_da_chave() {
        assert!(chave_de_texto(CHAVE_VETOR.as_bytes()).is_some());
        assert!(chave_de_texto(format!("{}\n", CHAVE_VETOR).as_bytes()).is_some());
        assert!(chave_de_texto(format!("{}\r\n", CHAVE_VETOR).as_bytes()).is_some());
        assert!(chave_de_texto(CHAVE_VETOR.to_uppercase().as_bytes()).is_some());
        assert!(chave_de_texto(b"").is_none());
        assert!(chave_de_texto(&CHAVE_VETOR.as_bytes()[..62]).is_none());
        assert!(chave_de_texto(format!("{}00", CHAVE_VETOR).as_bytes()).is_none());
        assert!(chave_de_texto(format!(" {}", CHAVE_VETOR).as_bytes()).is_none());
        assert!(chave_de_texto(CHAVE_VETOR.replace('a', "g").as_bytes()).is_none());
    }

    #[test]
    fn so_assina_os_avisos_da_maquina() {
        let api = "https://remotehub.selectoperadora.com.br/rd";
        for (url, esperado) in [
            ("https://remotehub.selectoperadora.com.br/rd/api/heartbeat", Some("/rd/api/heartbeat")),
            ("https://remotehub.selectoperadora.com.br/rd/api/sysinfo", Some("/rd/api/sysinfo")),
            ("https://remotehub.selectoperadora.com.br/rd/api/audit/conn", Some("/rd/api/audit/conn")),
            ("https://remotehub.selectoperadora.com.br/rd/api/audit/file", Some("/rd/api/audit/file")),
            ("https://remotehub.selectoperadora.com.br/rd/api/audit/alarm", Some("/rd/api/audit/alarm")),
            ("https://remotehub.selectoperadora.com.br/rd/api/login", None),
            ("https://remotehub.selectoperadora.com.br/rd/api/sysinfo_ver", None),
            ("https://remotehub.selectoperadora.com.br/rd/api/ab/get", None),
            ("https://remotehub.selectoperadora.com.br/rd/api/heartbeat?x=1", None),
            ("https://outro.exemplo.com/rd/api/heartbeat", None),
            ("https://remotehub.selectoperadora.com.br.exemplo.com/rd/api/heartbeat", None),
        ] {
            assert_eq!(caminho_assinavel(url, api).as_deref(), esperado, "{}", url);
        }
        assert_eq!(caminho_assinavel("https://x/rd/api/heartbeat", ""), None);
        // com porta no api-server o caminho continua sendo só o caminho
        assert_eq!(
            caminho_assinavel("https://h:8495/rd/api/heartbeat", "https://h:8495/rd").as_deref(),
            Some("/rd/api/heartbeat")
        );
    }

    // Não mexe nos mapas globais (outros testes do crate leem e restauram a configuração ao mesmo
    // tempo): confere as listas que `init()` aplica.
    #[test]
    fn travas_desligam_o_que_esconde_ou_atualiza() {
        for chave in ["allow-hide-cm", "enable-privacy-mode", "allow-auto-update"] {
            let v = TRAVAS.iter().find(|(k, _)| *k == chave).map(|(_, v)| *v);
            assert_eq!(v, Some("N"), "{}", chave);
            assert!(!config::option2bool(chave, "N"));
        }
        let v = TRAVAS_LOCAIS
            .iter()
            .find(|(k, _)| *k == "enable-check-update")
            .map(|(_, v)| *v);
        assert_eq!(v, Some("N"));
        assert!(!config::option2bool("enable-check-update", "N"));
        // nenhuma trava pode ligar alguma coisa
        assert!(TRAVAS.iter().chain(TRAVAS_LOCAIS).all(|(_, v)| *v == "N"));
        assert!(PRIVACIDADE_BLOQUEADA && SEM_ATUALIZACAO);
    }

    #[test]
    fn servidor_travado() {
        let api = SERVIDOR
            .iter()
            .find(|(k, _)| *k == "api-server")
            .map(|(_, v)| *v)
            .unwrap();
        assert!(api.starts_with("https://") && !api.ends_with('/'));
        assert!(SERVIDOR.iter().all(|(_, v)| !v.is_empty()));
        let chaves: Vec<_> = SERVIDOR.iter().map(|(k, _)| *k).collect();
        for k in ["custom-rendezvous-server", "relay-server", "api-server", "key"] {
            assert!(chaves.contains(&k), "{}", k);
        }
    }
}
