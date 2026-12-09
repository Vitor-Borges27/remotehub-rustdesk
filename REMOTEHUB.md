# RemoteHub — build próprio baseado no RustDesk

Este repositório é um **trabalho derivado do [RustDesk](https://github.com/rustdesk/rustdesk)**, versão **1.5.3**
(tag `1.5.3`, commit `95cca3f661f635b3cc85c04935fe8d96d8f432ef`; submódulo `libs/hbb_common` em
`fae47e024dd83cef6aaecde0aa7d11731df11649`, **sem mudança**). Não é o RustDesk oficial nem é mantido pela equipe do RustDesk.

É o programa instalado nas **máquinas controladas** pelo RemoteHub (sistema de acesso remoto de suporte). O técnico
continua usando o client oficial do RustDesk.

## Licença e aviso de modificação (AGPL-3.0)

O RustDesk é distribuído sob a **GNU Affero General Public License v3.0** (arquivo `LICENSE`, mantido como está). Este
trabalho derivado inteiro, incluindo os arquivos novos, também está sob a AGPL-3.0. Os avisos de copyright do
RustDesk foram mantidos.

**Modificado pelo RemoteHub em 09/12/2026.** Todo trecho mudado está marcado com `RemoteHub:`
(`git grep -n "RemoteHub"` lista o patch inteiro). O código-fonte correspondente a cada binário distribuído é o commit
indicado no `BUILD.txt` que acompanha o binário.

## O aviso de conexão não pode ser escondido

Regra do RemoteHub: **o aviso de conexão fica SEMPRE visível na máquina**. É suporte, não vigilância. Este build fecha
isso no código, em três camadas, além da trava que o agente do RemoteHub já faz:

1. `src/ipc.rs`: a janela de conexão pergunta `hide_cm` e a resposta é sempre `false`;
2. `src/hbbs_http/sync.rs`: o servidor não consegue mandar `allow-hide-cm` pela strategy do heartbeat;
3. `src/remotehub.rs`: `allow-hide-cm = N` fixo (OVERWRITE_SETTINGS), por cima da configuração salva e de `--option`.

Também ficam bloqueados o **modo privacidade** (apagar a tela de quem está na máquina) e a **atualização automática**.
Não remova nem enfraqueça essas travas.

## Mudanças em relação ao 1.5.3

| Arquivo | Mudança |
|---|---|
| `src/remotehub.rs` (novo) | `init()`: travas (OVERWRITE, ninguém muda pela tela, por `--option` nem pela strategy): servidor do RemoteHub (`custom-rendezvous-server`, `relay-server`, `key` pública do hbbs, `api-server`; trocar de servidor exige build novo), `allow-hide-cm = N`, `enable-privacy-mode = N`, `allow-auto-update = N`; local `enable-check-update = N`). Assinatura HMAC-SHA256 dos avisos da máquina (protocolo v1 do RemoteHub), chave lida de `%ProgramData%\RemoteHub\aviso.chave`. Testes, incluindo o vetor do protocolo. |
| `src/lib.rs` | `mod remotehub;` |
| `src/common.rs` | `load_custom_client` chama `remotehub::init()`; `post_request_` e `tcp_proxy_request` acrescentam os cabeçalhos de assinatura; `do_check_software_update` não consulta a RustDesk. |
| `src/updater.rs` | `start_auto_update` não faz nada. |
| `src/ipc.rs` | `hide_cm` sempre `false`. |
| `src/hbbs_http/sync.rs` | strategy recusa `allow-hide-cm`, `enable-privacy-mode` e `allow-auto-update` (testes ajustados). |
| `src/server/connection.rs` | modo privacidade recusado no lado controlado e não oferecido ao técnico. |
| `Cargo.toml`, `Cargo.lock` | dependência direta `hmac = "0.12"` (já estava no lock como 0.12.1, transitiva). |
| `.github/workflows/remotehub-build.yml` (novo) | compilação só Windows x64, à mão (`workflow_dispatch`), sem segredo e sem release. |
| `.github/workflows/{ci,flutter-ci,flutter-tag,flutter-nightly,fdroid,update-webpki-roots}.yml` | job com `if: github.repository == 'rustdesk/rustdesk'` (não rodam no fork). |
| `REMOTEHUB.md` (novo) | este arquivo. |

**Não mudou**: `APP_NAME` continua "RustDesk" (dele dependem a pasta de configuração, o ID da máquina, os pipes da IPC
e o nome do serviço); ícones; submódulo `hbb_common`; formato do ID e do uuid.

### Assinatura dos avisos (resumo)

Os avisos `POST <api-server>/api/heartbeat`, `/api/sysinfo`, `/api/audit/conn`, `/api/audit/file` e
`/api/audit/alarm` levam `X-RemoteHub-Hora` (segundos Unix), `X-RemoteHub-Nonce` (16 bytes aleatórios em hex, novo a
cada envio) e `X-RemoteHub-Assinatura: v1=<HMAC-SHA256 hex>` sobre
`v1\nPOST\n<caminho>\n<hora>\n<nonce>\n<sha256 hex do corpo>`. A chave (64 hex) é gravada pelo agente do RemoteHub num
arquivo que só SYSTEM e Administradores leem; o programa relê o arquivo quando ele muda (conferência no máximo a cada
30 s, releitura a cada 10 min). Sem chave, o aviso vai sem assinatura. A chave nunca vai para log. Outros pedidos
(login, catálogo do lado do técnico) não são assinados.

## Como compilar

No GitHub: **Actions → "RemoteHub - build Windows x64" → Run workflow**, com o número do build (`N` em
`1.5.3-remotehub.N`). Saída (artefato da execução, 30 dias):

- `rustdesk-1.5.3-remotehub.N-windows-x86_64.zip`: a pasta compilada (`rustdesk.exe`, DLLs, `BUILD-REMOTEHUB.txt`);
- `BUILD.txt`: commit, versões e link da execução;
- `conteudo.sha256`: SHA-256 do `rustdesk.exe` e das DLLs;
- `SHA256SUMS`.

O binário sai **sem assinatura de código**. A assinatura (Authenticode do `rustdesk.exe` e das DLLs) é feita fora do
GitHub, no PC do responsável. Nenhum segredo fica no repositório nem no workflow.

Localmente (Windows, mesmo ambiente do upstream: Rust 1.75, Flutter 3.24.5, LLVM 15, vcpkg `x64-windows-static`):

```
python3 build.py --portable --flutter --skip-portable-pack --hwcodec --vram
cargo test --locked --release --lib --features "$(python3 build.py --portable --flutter --skip-portable-pack --hwcodec --vram --print-features)" -- remotehub::
```

## Atualizar para uma versão nova do RustDesk

```
git fetch upstream --tags
git rebase --onto <tag nova> 1.5.3 remotehub/1.5.3
git grep -n "RemoteHub"
```

Reler a cada versão quem manda cada aviso (`hbbs_http/sync.rs`, `server/connection.rs`, `post_request_` em
`common.rs`): o teste do vetor não percebe um gancho perdido.
