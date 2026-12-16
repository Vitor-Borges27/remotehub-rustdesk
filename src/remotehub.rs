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
// 3. App do técnico (modificado em 2026-12-11; só com REMOTEHUB_VARIANTE=tecnico na compilação):
//    nome "RemoteHub", só cliente, WebSocket travado, ID próprio, links `remotehub://` restritos
//    (`ler_link_tecnico`, `args_tecnico_aceitos`). Ver o bloco "variante" abaixo e REMOTEHUB.md.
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
/// Servidor só pelo build: o nome do executável (`rustdesk-host=…,key=…,api=….exe`) e a variável
/// RUSTDESK_APPNAME não trocam servidor, chave nem api-server (src/platform/windows.rs).
pub const SERVIDOR_TRAVADO: bool = true;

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
    if TECNICO {
        garantir_id_tecnico();
        #[cfg(windows)]
        esquema_portatil();
    }
    Travas
}

/// App do técnico rodando como .exe solto (sem instalar): o Windows só conhece `remotehub://`
/// depois da instalação (HKEY_CLASSES_ROOT, `get_after_install`). Sem instalação, registra o
/// esquema só para o usuário (HKCU\Software\Classes, sem administrador) apontando para ESTE .exe,
/// a cada abertura (a pasta pode ter mudado). Instalado, a instalação vale e a entrada do usuário
/// sai (em HKCU ela teria prioridade e apontaria para uma cópia solta). O link continua tendo de
/// vir assinado pela API para abrir sessão ou vínculo: o registro só diz qual programa o recebe.
#[cfg(windows)]
fn esquema_portatil() {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let caminho = format!("Software\\Classes\\{}", ESQUEMA_TECNICO);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if crate::platform::is_installed() {
        hkcu.delete_subkey_all(&caminho).ok();
        return;
    }
    let exe = match std::env::current_exe() {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(_) => return,
    };
    if exe.contains('"') {
        return;
    }
    let comando = format!("\"{}\" \"%1\"", exe);
    let icone = format!("\"{}\",0", exe);
    let resultado = (|| -> std::io::Result<()> {
        let (raiz, _) = hkcu.create_subkey(&caminho)?;
        raiz.set_value("", &format!("URL:{}", NOME_TECNICO))?;
        raiz.set_value("URL Protocol", &"")?;
        let (ic, _) = raiz.create_subkey("DefaultIcon")?;
        ic.set_value("", &icone)?;
        let (cmd, _) = raiz.create_subkey("shell\\open\\command")?;
        let atual: String = cmd.get_value("").unwrap_or_default();
        if atual != comando {
            cmd.set_value("", &comando)?;
        }
        Ok(())
    })();
    if let Err(e) = resultado {
        log::warn!("remotehub: esquema do app solto nao registrado: {}", e);
    }
}

fn aplicar_travas() {
    if TECNICO {
        // Antes de qualquer leitura da configuração: o nome decide a pasta dela.
        aplicar_tecnico();
    }
    {
        let mut travas = config::OVERWRITE_SETTINGS.write().unwrap();
        let tecnico: &[(&str, &str)] = if TECNICO { TRAVAS_TECNICO } else { &[] };
        for (k, v) in SERVIDOR.iter().chain(TRAVAS).chain(tecnico) {
            travas.insert((*k).to_owned(), (*v).to_owned());
        }
    }
    let mut locais = config::OVERWRITE_LOCAL_SETTINGS.write().unwrap();
    for (k, v) in TRAVAS_LOCAIS {
        locais.insert((*k).to_owned(), (*v).to_owned());
    }
}

// ─── variante: máquina controlada | app do técnico ────────────────────────────────────────────
//
// O mesmo código gera os dois programas. A variante é escolhida NA COMPILAÇÃO pela variável de
// ambiente REMOTEHUB_VARIANTE (`maquina`, o padrão, ou `tecnico`); o cargo recompila quando ela
// muda (option_env! entra na lista de dependências da compilação). A máquina controlada continua
// com APP_NAME "RustDesk" (ID, serviço e pasta dependem dele) e não muda nada com este bloco.
//
// App do técnico ("RemoteHub"): só cliente (conn-type = outgoing: não registra no hbbs, não
// instala serviço, não aceita conexão), outra pasta de configuração (%APPDATA%\RemoteHub), outro
// esquema de link (remotehub://, registrado na instalação a partir do nome), WebSocket travado
// (allow-websocket = Y, websocket-port = 21120, rustdesk/rustdesk#16691) e sem campo de ID na tela
// (a sessão só nasce no painel). Convive no mesmo PC com o RustDesk oficial e com o nosso build da
// máquina controlada: nome, pasta, pipes da IPC, janela (título) e esquema são outros.

const fn igual(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const VARIANTE: Option<&str> = option_env!("REMOTEHUB_VARIANTE");

/// true no app do técnico (compilado com REMOTEHUB_VARIANTE=tecnico).
pub const TECNICO: bool = match VARIANTE {
    Some(v) => igual(v, "tecnico"),
    None => false,
};

// Valor desconhecido não compila (erro de digitação não pode gerar o programa errado).
const _: () = assert!(match VARIANTE {
    Some(v) => igual(v, "tecnico") || igual(v, "maquina") || v.is_empty(),
    None => true,
});

/// Nome do app do técnico. Daqui saem a pasta da configuração, o esquema `remotehub://`, o
/// executável instalado (`RemoteHub.exe`), a pasta em Arquivos de Programas e o título da janela.
pub const NOME_TECNICO: &str = "RemoteHub";

/// Opção embutida que a tela (Flutter) lê por `mainGetBuildinOption` para saber que é o app do
/// técnico (mesmo nome em flutter/lib/remotehub/tecnico.dart).
pub const OPCAO_TECNICO: &str = "remotehub-tecnico";

/// Travas a mais do app do técnico (OVERWRITE_SETTINGS). Só valem com TECNICO.
const TRAVAS_TECNICO: &[(&str, &str)] = &[
    // Sessão do técnico pelo WebSocket na 21120 (nginx com TLS), como no CLAUDE.md do RemoteHub.
    ("allow-websocket", "Y"),
    ("websocket-port", "21120"),
];

/// Opções embutidas (BUILTIN_SETTINGS) do app do técnico: escondem da tela o que está travado.
const EMBUTIDAS_TECNICO: &[(&str, &str)] = &[
    (OPCAO_TECNICO, "Y"),
    ("hide-server-settings", "Y"),
    ("hide-websocket-settings", "Y"),
    ("hide-security-settings", "Y"),
    ("hide-stop-service", "Y"),
];

fn aplicar_tecnico() {
    *config::APP_NAME.write().unwrap() = NOME_TECNICO.to_owned();
    // Só cliente: sem serviço, sem registro no hbbs, sem aceitar conexão (upstream: "outgoing only").
    config::HARD_SETTINGS
        .write()
        .unwrap()
        .insert("conn-type".to_owned(), "outgoing".to_owned());
    let mut embutidas = config::BUILTIN_SETTINGS.write().unwrap();
    for (k, v) in EMBUTIDAS_TECNICO {
        embutidas.insert((*k).to_owned(), (*v).to_owned());
    }
}

/// O ID automático do RustDesk vem do MAC (no máximo 0x1FFFFFFF = 536.870.911): o app do técnico
/// teria o MESMO ID inicial do RustDesk oficial e da máquina controlada no mesmo PC. Como ele não
/// registra no hbbs (nunca troca de ID por conflito), sorteia um ID numa faixa que o MAC não
/// alcança (1.000.000.000 a 1.999.999.999, a mesma do celular no upstream), uma vez só.
fn garantir_id_tecnico() {
    if !Config::get_id_or(String::new()).is_empty() {
        return;
    }
    Config::set_id(&id_tecnico(OsRng.next_u32()));
}

fn id_tecnico(sorteio: u32) -> String {
    (1_000_000_000u32 + sorteio % 1_000_000_000).to_string()
}

// ─── links do app do técnico ──────────────────────────────────────────────────────────────────
//
// O navegador (painel) só abre o app com estes formatos. O resto é recusado aqui (core_main, antes
// da tela) e de novo na tela (flutter/lib/remotehub/tecnico.dart):
//   remotehub://<id>?password=<senha codificada>   sessão autorizada pelo painel
//   remotehub://parear?codigo=XXXX-XXXX           "Vincular este computador"
//   remotehub://                                   só traz a janela para a frente
// Nada de `id@servidor`, `?key=`, `relay`, `connect/`, `file-transfer/`, `terminal/`,
// `port-forward/`, `rdp/`, `config/`, `password/` nem outro parâmetro.

pub const ESQUEMA_TECNICO: &str = "remotehub";

/// Alfabeto do código de pareamento (igual ao do RemoteHub, api/src/rustdesk/pareamento.js).
const ALFABETO_PAREAMENTO: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
/// Teto do valor codificado da senha (política: até 128 caracteres; codificado até 3 bytes cada).
const SENHA_CODIFICADA_MAX: usize = 128 * 3;

#[allow(dead_code)] // os campos servem à tela e aos testes
#[derive(Debug, PartialEq, Eq)]
pub enum LinkTecnico {
    Abrir,
    Conectar { id: String },
    Parear { codigo: String },
}

/// `<esquema>:` no começo, sem diferenciar maiúsculas (sem fatiar texto fora de ASCII).
fn comeca_com(s: &str, prefixo: &str) -> bool {
    s.as_bytes()
        .get(..prefixo.len())
        .map_or(false, |p| p.eq_ignore_ascii_case(prefixo.as_bytes()))
}

// ─── assinatura dos links (protocolo v1, docs/a2-link-assinado.md no RemoteHub) ────────────────
//
// O Windows deixa QUALQUER página abrir `remotehub://`. Por isso sessão e vínculo só valem com a
// assinatura Ed25519 da API (api/src/utils/linkApp.js), feita no clique do painel:
//   sessão:  RemoteHub-link-v1\nsessao\n<id>\n<sha256 hex da senha decodificada>\n<exp>\n<nonce>
//   vínculo: RemoteHub-link-v1\nparear\n<código XXXX-XXXX>\n<exp>\n<nonce>
// O único portão é o core_main (args_tecnico_aceitos): no Windows o runner chama o core antes de
// repassar o link para a janela já aberta, então todo link passa por aqui.

/// Chaves públicas Ed25519 (base64, 32 bytes) aceitas: a atual e, na troca, a próxima. São as
/// mostradas por deploy/configurar-link.sh no srv03. Vazia = nenhum link de sessão/vínculo abre.
pub const CHAVES_LINK: &[&str] = &[
    // gerada no srv03 em 11/12/2026 (deploy/configurar-link.sh)
    "Z4Il6BY6RRj/LEmfTDiWE6TCcAs8aHBSJCiJt/RcdHo=",
];
const PREFIXO_LINK: &str = "RemoteHub-link-v1";
/// Folga para o relógio do PC do técnico.
const FOLGA_RELOGIO_S: u64 = 300;
/// Validade máxima que a API dá (vínculo: 5 min; sessão: 60 s).
const VALIDADE_MAX_S: u64 = 600;

fn agora_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Valores dos parâmetros pedidos, exatamente estes (nem um a mais, nem a menos), em qualquer ordem.
fn exatamente<'a>(params: &[(&'a str, &'a str)], nomes: &[&str]) -> Option<Vec<&'a str>> {
    if params.len() != nomes.len() {
        return None;
    }
    nomes
        .iter()
        .map(|n| params.iter().find(|(k, _)| k == n).map(|(_, v)| *v))
        .collect()
}

/// `%XX` → bytes (só depois de `percent_valido`).
fn percent_decodificar(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h = std::str::from_utf8(&b[i + 1..i + 3]).ok();
            if let Some(x) = h.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                v.push(x);
                i += 3;
                continue;
            }
        }
        v.push(b[i]);
        i += 1;
    }
    v
}

/// Confere validade (relógio do PC) e assinatura contra as chaves dadas.
fn assinatura_confere(msg: &str, exp: &str, nonce: &str, sig: &str, chaves: &[&str], agora: u64) -> bool {
    use hbb_common::base64::{engine::general_purpose, Engine as _};
    use hbb_common::sodiumoxide::crypto::sign;
    if exp.is_empty() || exp.len() > 12 || !exp.bytes().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let Ok(exp) = exp.parse::<u64>() else { return false };
    if agora > exp + FOLGA_RELOGIO_S || exp > agora + VALIDADE_MAX_S + FOLGA_RELOGIO_S {
        return false;
    }
    if nonce.len() != 32 || !nonce.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        return false;
    }
    let Ok(sig) = general_purpose::URL_SAFE_NO_PAD.decode(sig) else { return false };
    if sig.len() != 64 {
        return false;
    }
    let mut assinado = sig;
    assinado.extend_from_slice(msg.as_bytes());
    chaves.iter().any(|c| {
        general_purpose::STANDARD
            .decode(c)
            .ok()
            .and_then(|b| sign::PublicKey::from_slice(&b))
            .map_or(false, |pk| sign::verify(&assinado, &pk).is_ok())
    })
}

/// Lê um link do app do técnico. None para qualquer coisa fora dos formatos aceitos ou sem a
/// assinatura da API. A senha não é devolvida: só conferida (quem a lê é a tela, do mesmo link).
pub fn ler_link_tecnico(link: &str) -> Option<LinkTecnico> {
    let r = ler_link_tecnico_com(link, CHAVES_LINK, agora_s());
    if r.is_none() && comeca_com(link, &format!("{}:", ESQUEMA_TECNICO)) {
        // só o fato; nunca o link (tem a senha)
        log::warn!("RemoteHub: link recusado (formato ou assinatura)");
    }
    r
}

fn ler_link_tecnico_com(link: &str, chaves: &[&str], agora: u64) -> Option<LinkTecnico> {
    let prefixo = format!("{}://", ESQUEMA_TECNICO);
    if !comeca_com(link, &prefixo) {
        return None;
    }
    let resto = &link[prefixo.len()..];
    // Só ASCII de URL sem nada que mude a leitura do link (#, @, :, \, +, espaço, aspas...).
    if !resto
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"/?=&-%._~!*'()_".contains(&c))
    {
        return None;
    }
    let (alvo, consulta) = match resto.split_once('?') {
        Some((a, c)) => (a, Some(c)),
        None => (resto, None),
    };
    if consulta.is_none() && alvo.bytes().all(|c| c == b'/') {
        return Some(LinkTecnico::Abrir);
    }
    // Uma barra no fim é tolerada (o Windows ou o navegador às vezes acrescentam).
    let alvo = alvo.strip_suffix('/').unwrap_or(alvo);
    let params = parametros(consulta?)?;
    if alvo == "parear" {
        let v = exatamente(&params, &["codigo", "exp", "n", "sig"])?;
        let codigo = codigo_pareamento(v[0])?;
        let msg = [PREFIXO_LINK, "parear", &codigo, v[1], v[2]].join("\n");
        if !assinatura_confere(&msg, v[1], v[2], v[3], chaves, agora) {
            return None;
        }
        return Some(LinkTecnico::Parear { codigo });
    }
    // ID do catálogo do RemoteHub: só dígitos, 6 a 15 (igual ao maquinasController da API).
    if !(6..=15).contains(&alvo.len()) || !alvo.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let v = exatamente(&params, &["password", "exp", "n", "sig"])?;
    let senha = v[0];
    if senha.is_empty() || senha.len() > SENHA_CODIFICADA_MAX || !percent_valido(senha) {
        return None;
    }
    let hash = hex_minusculo(&Sha256::digest(percent_decodificar(senha)));
    let msg = [PREFIXO_LINK, "sessao", alvo, &hash, v[1], v[2]].join("\n");
    if !assinatura_confere(&msg, v[1], v[2], v[3], chaves, agora) {
        return None;
    }
    Some(LinkTecnico::Conectar {
        id: alvo.to_owned(),
    })
}

/// `k=v&k=v` → pares. Recusa parâmetro sem `=`, chave vazia, repetida ou fora de minúsculas.
fn parametros(consulta: &str) -> Option<Vec<(&str, &str)>> {
    let mut v: Vec<(&str, &str)> = Vec::new();
    for par in consulta.split('&') {
        let (k, valor) = par.split_once('=')?;
        if k.is_empty()
            || !k.bytes().all(|c| c.is_ascii_lowercase())
            || v.iter().any(|(k2, _)| *k2 == k)
        {
            return None;
        }
        v.push((k, valor));
    }
    Some(v)
}

/// `%` só seguido de dois dígitos hex.
fn percent_valido(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if i + 2 >= b.len() || !b[i + 1].is_ascii_hexdigit() || !b[i + 2].is_ascii_hexdigit() {
                return false;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    true
}

/// `XXXX-XXXX` ou `XXXXXXXX`, letras do alfabeto (maiúsculas ou minúsculas) → `XXXX-XXXX`.
fn codigo_pareamento(s: &str) -> Option<String> {
    if !s.is_ascii() {
        return None;
    }
    let limpo = match s.len() {
        8 => s.to_owned(),
        9 if s.as_bytes()[4] == b'-' => format!("{}{}", &s[..4], &s[5..]),
        _ => return None,
    }
    .to_ascii_uppercase();
    if !limpo.chars().all(|c| ALFABETO_PAREAMENTO.contains(c)) {
        return None;
    }
    Some(format!("{}-{}", &limpo[..4], &limpo[4..]))
}

/// Argumentos que abrem conexão pela linha de comando (upstream). No app do técnico, nenhum: a
/// sessão só nasce no painel, pelo link.
const ARGS_CONEXAO: &[&str] = &[
    "--connect",
    "--play",
    "--file-transfer",
    "--view-camera",
    "--port-forward",
    "--terminal",
    "--terminal-admin",
    "--rdp",
];

/// App do técnico: confere os argumentos do processo (sem o executável) no começo do core_main.
/// Recusa argumento de conexão por ID, link fora dos formatos aceitos e link junto de qualquer
/// outro argumento (o navegador passa só o link: argumento a mais é injeção).
pub fn args_tecnico_aceitos(args: &[String]) -> bool {
    if args.iter().any(|a| ARGS_CONEXAO.contains(&a.as_str())) {
        return false;
    }
    let esquema = format!("{}:", ESQUEMA_TECNICO);
    if !args.iter().any(|a| comeca_com(a, &esquema)) {
        return true;
    }
    args.len() == 1 && ler_link_tecnico(&args[0]).is_some()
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
        assert!(SERVIDOR_TRAVADO);
    }

    #[cfg(windows)]
    #[test]
    fn nome_do_executavel_nao_troca_servidor() {
        assert!(crate::platform::windows::get_license_from_exe_name().is_err());
    }

    // ─── app do técnico ───────────────────────────────────────────────────────────────────────

    #[test]
    fn variante() {
        // O teste roda nas duas variantes; o que muda é só o valor de TECNICO.
        assert_eq!(TECNICO, option_env!("REMOTEHUB_VARIANTE") == Some("tecnico"));
        assert_eq!(NOME_TECNICO.to_lowercase(), ESQUEMA_TECNICO);
        assert_ne!(NOME_TECNICO, "RustDesk");
        assert!(igual("tecnico", "tecnico") && !igual("tecnico", "tecnic") && !igual("a", "b"));
    }

    #[test]
    fn travas_do_tecnico() {
        let ws = TRAVAS_TECNICO.iter().find(|(k, _)| *k == "allow-websocket").map(|(_, v)| *v);
        assert_eq!(ws, Some("Y"));
        assert!(config::option2bool("allow-websocket", "Y"));
        let porta = TRAVAS_TECNICO.iter().find(|(k, _)| *k == "websocket-port").map(|(_, v)| *v);
        assert_eq!(porta, Some("21120"));
        // não religa nada do que as travas comuns desligam
        for (k, _) in TRAVAS_TECNICO {
            assert!(!TRAVAS.iter().any(|(k2, _)| k2 == k), "{}", k);
        }
        assert!(EMBUTIDAS_TECNICO.contains(&(OPCAO_TECNICO, "Y")));
    }

    #[test]
    fn id_do_tecnico_fora_da_faixa_do_mac() {
        for s in [0u32, 1, 999_999_999, 1_000_000_000, u32::MAX] {
            let id: u64 = id_tecnico(s).parse().unwrap();
            assert!((1_000_000_000..2_000_000_000).contains(&id), "{}", id);
            assert!(id > 0x1FFF_FFFF);
            assert_eq!(id_tecnico(s).len(), 10);
        }
    }

    // ─── links assinados: mesmo vetor de api/test/linkApp.test.js (RemoteHub) ──────────────────
    const PUB_VETOR: &str = "A6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg=";
    const NONCE_VETOR: &str = "00112233445566778899aabbccddeeff";
    const AGORA: u64 = 1765300000;
    const SESSAO_VETOR: &str = "remotehub://123456789?password=SenhaEmpresaForte-2026&exp=1765300060&n=00112233445566778899aabbccddeeff&sig=51LYjwdRZkQPTLG93jU3hEJse1Riy2Qtu0y1HOc0-BzqPmAwKYbtwP56Ooe1ncZdgW8avlIKwhF3BRval8MpDA";
    const PAREAR_VETOR: &str = "remotehub://parear?codigo=ABCD-EFGH&exp=1765300300&n=00112233445566778899aabbccddeeff&sig=SFEFEi3BJr7Oa_g7ulhXKh0js1Dhx1xIGFGmrg7na6lIzWC2pYsCRzsYiTsP6NkhYPY7rL-sCBdlpzoYZJIvBw";

    fn ler(link: &str) -> Option<LinkTecnico> {
        ler_link_tecnico_com(link, &[PUB_VETOR], AGORA)
    }

    /// Assina como a API (semente 00..1f): `sessao` com a senha codificada, ou `parear`.
    fn assinar_link(tipo: &str, alvo: &str, valor: &str, exp: u64) -> String {
        use hbb_common::base64::{engine::general_purpose, Engine as _};
        use hbb_common::sodiumoxide::crypto::sign;
        let semente: Vec<u8> = (0u8..32).collect();
        let (_, sk) = sign::keypair_from_seed(&sign::Seed::from_slice(&semente).unwrap());
        let msg = if tipo == "sessao" {
            let hash = hex_minusculo(&Sha256::digest(percent_decodificar(valor)));
            [PREFIXO_LINK, "sessao", alvo, &hash, &exp.to_string(), NONCE_VETOR].join("\n")
        } else {
            [PREFIXO_LINK, "parear", valor, &exp.to_string(), NONCE_VETOR].join("\n")
        };
        let assinado = sign::sign(msg.as_bytes(), &sk);
        let sig = general_purpose::URL_SAFE_NO_PAD.encode(&assinado[..64]);
        if tipo == "sessao" {
            format!("remotehub://{}?password={}&exp={}&n={}&sig={}", alvo, valor, exp, NONCE_VETOR, sig)
        } else {
            format!("remotehub://parear?codigo={}&exp={}&n={}&sig={}", valor, exp, NONCE_VETOR, sig)
        }
    }

    #[test]
    fn vetor_dos_links() {
        // a semente 00..1f gera a pública do vetor, e o assinador do teste bate com a API
        assert_eq!(assinar_link("sessao", "123456789", "SenhaEmpresaForte-2026", AGORA + 60), SESSAO_VETOR);
        assert_eq!(assinar_link("parear", "", "ABCD-EFGH", AGORA + 300), PAREAR_VETOR);
        assert_eq!(ler(SESSAO_VETOR), Some(LinkTecnico::Conectar { id: "123456789".into() }));
        assert_eq!(ler(PAREAR_VETOR), Some(LinkTecnico::Parear { codigo: "ABCD-EFGH".into() }));
        // ordem dos parâmetros não importa
        let trocado = SESSAO_VETOR.replace("password=SenhaEmpresaForte-2026&exp=1765300060", "exp=1765300060&password=SenhaEmpresaForte-2026");
        assert!(ler(&trocado).is_some());
    }

    #[test]
    fn links_aceitos() {
        use LinkTecnico::*;
        let conectar = |id: &str| Some(Conectar { id: id.to_owned() });
        let s = |id: &str, senha: &str| assinar_link("sessao", id, senha, AGORA + 60);
        for (link, esperado) in [
            (s("123456789", "abc"), conectar("123456789")),
            (s("123456789", "abc").replacen("789?", "789/?", 1), conectar("123456789")),
            (s("123456789", "abc").replacen("remotehub", "REMOTEHUB", 1), conectar("123456789")),
            (s("1234567890", "Senha%40Forte%2B1"), conectar("1234567890")),
            (s("123456", "x"), conectar("123456")),
            (s("123456789012345", "x"), conectar("123456789012345")),
            (assinar_link("parear", "", "ABCD-EF23", AGORA + 300), Some(Parear { codigo: "ABCD-EF23".into() })),
            ("remotehub://".to_owned(), Some(Abrir)),
            ("remotehub:///".to_owned(), Some(Abrir)),
        ] {
            assert_eq!(ler(&link), esperado, "{}", link);
        }
        // relógio do PC com folga de 5 min para os dois lados
        let l = s("123456789", "abc");
        assert!(ler_link_tecnico_com(&l, &[PUB_VETOR], AGORA + 60 + 300).is_some());
        assert!(ler_link_tecnico_com(&l, &[PUB_VETOR], AGORA - 300).is_some());
        // duas chaves (troca): vale com qualquer uma
        let outra = "KXo/KjNkdyfDwtfHkm17HPf2adaLtNTDPCaP60Zg+L8=";
        assert!(ler_link_tecnico_com(&l, &[outra, PUB_VETOR], AGORA).is_some());
    }

    #[test]
    fn links_sem_assinatura_valida_recusados() {
        let ok = assinar_link("sessao", "123456789", "abc", AGORA + 60);
        let outra = "KXo/KjNkdyfDwtfHkm17HPf2adaLtNTDPCaP60Zg+L8=";
        for (link, quando, chaves, porque) in [
            ("remotehub://123456789?password=abc".to_owned(), AGORA, vec![PUB_VETOR], "sem assinatura (formato antigo)"),
            ("remotehub://parear?codigo=ABCD-EF23".to_owned(), AGORA, vec![PUB_VETOR], "vínculo sem assinatura"),
            (ok.clone(), AGORA, vec![outra], "chave desconhecida"),
            (ok.clone(), AGORA, vec![], "nenhuma chave no build"),
            (ok.clone(), AGORA + 60 + 301, vec![PUB_VETOR], "vencido"),
            (assinar_link("sessao", "123456789", "abc", AGORA + 2000), AGORA, vec![PUB_VETOR], "validade longa demais"),
            (ok.replacen("password=abc", "password=abd", 1), AGORA, vec![PUB_VETOR], "senha trocada"),
            (ok.replacen("123456789?", "123456780?", 1), AGORA, vec![PUB_VETOR], "outra máquina"),
            (ok.replacen("exp=1765300060", "exp=1765300061", 1), AGORA, vec![PUB_VETOR], "validade mexida"),
            (ok.replacen(NONCE_VETOR, "ffeeddccbbaa99887766554433221100", 1), AGORA, vec![PUB_VETOR], "nonce trocado"),
            (ok.replacen("&sig=", "&sig=A", 1), AGORA, vec![PUB_VETOR], "assinatura com tamanho errado"),
            (ok.clone() + "&key=AAAA", AGORA, vec![PUB_VETOR], "parâmetro a mais, mesmo assinado"),
            (ok.clone() + "&relay=true", AGORA, vec![PUB_VETOR], "relay, mesmo assinado"),
            (ok.replacen("123456789?", "123456789@outro.exemplo.com?", 1), AGORA, vec![PUB_VETOR], "outro servidor"),
            // assinatura de vínculo usada como sessão (mesmos campos)
            (PAREAR_VETOR.replacen("parear?codigo=ABCD-EFGH", "123456789?password=ABCD-EFGH", 1), AGORA, vec![PUB_VETOR], "vínculo como sessão"),
            (assinar_link("parear", "", "ABCD-EF23", AGORA + 300).replacen("ABCD-EF23", "ABCD-EF24", 1), AGORA, vec![PUB_VETOR], "código trocado"),
        ] {
            assert_eq!(ler_link_tecnico_com(&link, &chaves, quando), None, "{}: {}", porque, link);
        }
        // o build sai sem chave até o dono gerar a dele: nada abre
        assert_eq!(ler_link_tecnico(SESSAO_VETOR).is_some(), CHAVES_LINK.contains(&PUB_VETOR));
        assert!(!CHAVES_LINK.contains(&PUB_VETOR), "a chave do vetor de teste nunca vai para o build");
        assert!((1..=2).contains(&CHAVES_LINK.len()), "uma ou duas chaves (atual e próxima)");
        for c in CHAVES_LINK {
            use hbb_common::base64::{engine::general_purpose, Engine as _};
            let b = general_purpose::STANDARD.decode(c).expect("chave em base64");
            assert!(hbb_common::sodiumoxide::crypto::sign::PublicKey::from_slice(&b).is_some(), "{}", c);
        }
    }

    #[test]
    fn links_recusados() {
        for link in [
            "",
            "rustdesk://123456789?password=abc",
            "remotehub:123456789?password=abc",
            "remotehubx://123456789?password=abc",
            "remotehub://123456789",
            "remotehub://123456789?password=",
            "remotehub://123456789?password=a%2",
            "remotehub://123456789?password=a%zz",
            "remotehub://123456789?password=abc&password=def",
            "remotehub://123456789?PASSWORD=abc",
            "remotehub://123456789?password=abc#x",
            "remotehub://123456789?password=a+b",
            "remotehub://123456789?password=a b",
            "remotehub://123456789?password=a\"b",
            "remotehub://123456789:21116?password=abc",
            "remotehub://12345?password=abc",
            "remotehub://1234567890123456?password=abc",
            "remotehub://12345678a?password=abc",
            "remotehub://123456789//?password=abc",
            "remotehub://connect/123456789?password=abc",
            "remotehub://file-transfer/123456789?password=abc",
            "remotehub://terminal/123456789?password=abc",
            "remotehub://terminal-admin/123456789?password=abc",
            "remotehub://port-forward/123456789?password=abc",
            "remotehub://rdp/123456789?password=abc",
            "remotehub://view-camera/123456789?password=abc",
            "remotehub://connection/new/123456789?password=abc",
            "remotehub://config/abc",
            "remotehub://password/abc",
            "remotehub://parear",
            "remotehub://parear?codigo=",
            "remotehub://parear?codigo=ABCD-EF2",
            "remotehub://parear?codigo=ABCDEF0I",
            "remotehub://123456789?password=á",
            "remotehubé",
        ] {
            assert_eq!(ler(link), None, "{}", link);
        }
        // formatos errados mesmo com a assinatura certa para os valores
        for (id, senha) in [("12345", "abc"), ("1234567890123456", "abc"), ("12345678a", "abc")] {
            assert_eq!(ler(&assinar_link("sessao", id, senha, AGORA + 60)), None, "{}", id);
        }
        assert_eq!(ler(&assinar_link("parear", "", "ABCDEF0I", AGORA + 300)), None);
        let grande = "a".repeat(SENHA_CODIFICADA_MAX + 1);
        assert_eq!(ler(&assinar_link("sessao", "123456789", &grande, AGORA + 60)), None);
        let no_limite = "a".repeat(SENHA_CODIFICADA_MAX);
        assert!(ler(&assinar_link("sessao", "123456789", &no_limite, AGORA + 60)).is_some());
    }

    #[test]
    fn argumentos_do_tecnico() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(args_tecnico_aceitos(&a(&[])));
        assert!(args_tecnico_aceitos(&a(&["--install"])));
        assert!(args_tecnico_aceitos(&a(&["--cm"])));
        assert!(args_tecnico_aceitos(&a(&["remotehub://"])));
        // sem chave no build (e sem assinatura), link de sessão/vínculo não passa do core_main
        assert!(!args_tecnico_aceitos(&a(&["remotehub://123456789?password=abc"])));
        assert!(!args_tecnico_aceitos(&a(&["remotehub://parear?codigo=ABCD-EF23"])));
        for flag in ARGS_CONEXAO {
            assert!(!args_tecnico_aceitos(&a(&[*flag, "123456789"])), "{}", flag);
        }
        assert!(!args_tecnico_aceitos(&a(&["remotehub://123456789?password=abc&key=x"])));
        assert!(!args_tecnico_aceitos(&a(&["remotehub://", "--uninstall"])));
        assert!(!args_tecnico_aceitos(&a(&["--uninstall", "remotehub://"])));
        assert!(!args_tecnico_aceitos(&a(&["RemoteHub:abc"])));
        assert!(!args_tecnico_aceitos(&a(&["é", "remotehub://"])));
    }
}
