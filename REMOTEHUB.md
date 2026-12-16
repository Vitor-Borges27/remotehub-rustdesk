# RemoteHub — build próprio baseado no RustDesk

Este repositório é um **trabalho derivado do [RustDesk](https://github.com/rustdesk/rustdesk)**, versão **1.5.3**
(tag `1.5.3`, commit `95cca3f661f635b3cc85c04935fe8d96d8f432ef`; submódulo `libs/hbb_common` em
`fae47e024dd83cef6aaecde0aa7d11731df11649`, **sem mudança**). Não é o RustDesk oficial nem é mantido pela equipe do RustDesk.

Do mesmo código saem dois programas (variante escolhida na compilação, ver "App do técnico"):

- o instalado nas **máquinas controladas** pelo RemoteHub (sistema de acesso remoto de suporte), que continua se
  chamando RustDesk por dentro;
- o **app do técnico "RemoteHub"** (desde 11/12/2026), só cliente, que substitui o client oficial do RustDesk do lado
  de quem atende.

## Licença e aviso de modificação (AGPL-3.0)

O RustDesk é distribuído sob a **GNU Affero General Public License v3.0** (arquivo `LICENSE`, mantido como está). Este
trabalho derivado inteiro, incluindo os arquivos novos, também está sob a AGPL-3.0. Os avisos de copyright do
RustDesk foram mantidos.

**Modificado pelo RemoteHub em 09/12/2026 e 11/12/2026 (app do técnico).** Todo trecho mudado está marcado com `RemoteHub:`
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
| `src/platform/windows.rs` | `get_license_from_exe_name` sempre recusa (11/12/2026): o nome do executável (`rustdesk-host=…,key=…,api=….exe`) e a variável `RUSTDESK_APPNAME` não trocam mais servidor, chave nem api-server (passavam por cima do OVERWRITE). Vale para as duas variantes. |
| `src/core_main.rs` | só no app do técnico: confere os argumentos (`remotehub::args_tecnico_aceitos`) antes de tudo. |
| `flutter/lib/remotehub/tecnico.dart` (novo), `flutter/lib/desktop/pages/desktop_home_page.dart` (só um `if (isRemoteHubTecnico)` no início do `build`: tela inicial própria), `flutter/lib/common.dart`, `flutter/lib/desktop/pages/connection_page.dart`, `flutter/lib/desktop/pages/desktop_setting_page.dart` | só no app do técnico: filtro dos links, tela inicial sem campo de ID, diálogo "Vincular este computador", aviso AGPL no "Sobre". |
| `flutter/lib/remotehub/sobre.dart` (novo), `flutter/lib/desktop/pages/desktop_setting_page.dart` | só no app do técnico (14/12/2026): "Sobre" próprio (versão, ID, links do painel, termos, privacidade; mantém o aviso AGPL e o copyright da Purslane), abas Conta e Impressora escondidas e barra lateral das Configurações no visual da tela inicial. O conteúdo das abas Geral/Rede/Exibição/Segurança mantém todas as opções do RustDesk, mas desde 14/12/2026 roda no tema do RemoteHub (`rhTemaConfiguracoes(brilho)` em `tecnico.dart`) e com `_Card` de borda 1 px, raio 6, sem sombra.  **Tema (15/12/2026): o app do técnico segue o tema escolhido (claro, escuro ou sistema) em tudo (tela inicial, Configurações, Sobre); cores só pela paleta `RhCores.of(context)` (`tecnico.dart`), nunca constante fixa clara; a barra lateral é sempre na tinta.** |
| `remotehub/tecnico/` (novo) | ícone (`app_icon.ico`), logo (`logo.png`) e `icon.svg` do app do técnico, copiados pelo workflow só na variante `tecnico`. |

**Não mudou** (máquina controlada): `APP_NAME` continua "RustDesk" (dele dependem a pasta de configuração, o ID da
máquina, os pipes da IPC e o nome do serviço); ícones; submódulo `hbb_common`; formato do ID e do uuid. Compilado sem
`REMOTEHUB_VARIANTE` (ou com `maquina`), o programa é o mesmo de antes, menos o nome do executável que já não troca
servidor.

## App do técnico (variante `tecnico`, 11/12/2026)

O técnico passa a usar o app **RemoteHub** em vez do RustDesk de prateleira. Mesmo código, compilado com
`REMOTEHUB_VARIANTE=tecnico` (`option_env!` em `src/remotehub.rs`; valor desconhecido não compila). No `init()`:

| O quê | Como | Efeito |
|---|---|---|
| Nome "RemoteHub" | `APP_NAME` (mesmo mecanismo do "custom client" do upstream, sem o `custom.txt` assinado pela RustDesk) | pasta `%APPDATA%\RemoteHub`, pipes `\\.\pipe\RemoteHub\…`, janela "RemoteHub", instala em `C:\Program Files\RemoteHub\RemoteHub.exe`, registra o esquema `remotehub://` (`HKCR\remotehub`, `get_after_install`) e textos com "RemoteHub" (`lang.rs`; "Powered by RustDesk" fica) |
| Só cliente | `conn-type = outgoing` (HARD_SETTINGS, "outgoing only" do upstream) | não cria serviço (`get_create_service`), não registra no hbbs (`RendezvousMediator::start_all`), não aceita conexão, sem ID/senha na tela, sem bandeja |
| Servidor e WebSocket travados | OVERWRITE: os quatro do servidor (iguais aos da máquina) + `allow-websocket = Y`, `websocket-port = 21120` | contorna o rustdesk/rustdesk#16691; o técnico não configura nada |
| ID próprio | sorteado uma vez em 1.000.000.000–1.999.999.999 | o ID automático do upstream vem do MAC (≤ 536.870.911) e seria igual ao do RustDesk oficial e ao da máquina controlada no mesmo PC |
| Tela | `remotehub-tecnico = Y` e `hide-server/websocket/security-settings`, `hide-stop-service` (BUILTIN) | lado direito da tela inicial troca o campo de ID, recentes, favoritos e catálogo por "As sessões são abertas pelo painel" + "Vincular este computador" |

**Tela inicial** (`RemoteHubTelaInicial` em `tecnico.dart`, design em `docs/design/app-tecnico-tela-inicial.html` do RemoteHub): barra lateral
tinta `#141629` (logo + nome; Início, Abrir o painel, Configurações, Sobre; quadro "Rodando sem instalar." + Instalar só quando não
instalado; situação "Pronto para atender" com a conta, ou "Não vinculado"; versão) e área clara com o ID do computador
("Copiar ID") e, conforme o caso, "Vincular à sua conta" (campo XXXX-XXXX + Vincular, mesma chamada do diálogo:
`remoteHubVincularComCodigo`) ou "Vínculo" (Conta; "Desvincular" abre o diálogo de sair da conta). "Vinculado em" não aparece
(o app não guarda a data). "Abrir o painel" usa o api-server travado sem o `/rd` final (`remoteHubUrlPainel`). O crédito ao
RustDesk e o aviso AGPL ficam em Sobre. Só no app do técnico: a tela da máquina controlada não muda. `RemoteHubPainelTecnico` (lado
direito antigo, ainda ligado em `connection_page.dart`) deixou de ser exibida.

**Links aceitos** (o resto é recusado no `core_main`, antes da tela e antes de repassar para a janela aberta, e de novo
em `remoteHubLinkToCmdArgs`):

- `remotehub://<id>?password=<senha com encodeURIComponent>&exp=…&n=…&sig=…`: ID só com 6 a 15 dígitos, só esses
  quatro parâmetros;
- `remotehub://parear?codigo=XXXX-XXXX&exp=…&n=…&sig=…`: abre o diálogo "Vincular este computador" com o código preenchido; o técnico
  confirma e o app chama `/api/login` com o código no campo senha (o mesmo pareamento de hoje);
- `remotehub://`: só traz a janela.

**Assinatura** (sessão e vínculo): Ed25519 da API do RemoteHub, feita no clique do painel (protocolo em
`docs/a2-link-assinado.md` do RemoteHub). Conferida em `ler_link_tecnico` (`src/remotehub.rs`) contra `CHAVES_LINK`
(até duas: a atual e a próxima), com validade pelo relógio do PC (folga de 5 min). `CHAVES_LINK` vazia = nenhum link
de sessão ou vínculo abre: a pública é a mostrada por `deploy/configurar-link.sh` no srv03.

Recusados: `id@servidor`, `/r@servidor`, `key`, `relay`, `request-approval`, parâmetro repetido ou desconhecido,
`connect/`, `file-transfer/`, `terminal/`, `port-forward/`, `rdp/`, `view-camera/`, `config/`, `password/`, link junto de
outro argumento, e `--connect`/`--play`/… pela linha de comando.

**Instalação**: abrir `RemoteHub.exe` do zip e clicar em Instalar, ou `RemoteHub.exe --silent-install` (administrador).
Instalado, o esquema `remotehub://` fica em HKEY_CLASSES_ROOT. **Sem instalar** (`.exe` solto do zip), o app registra o
esquema só para o usuário (HKCU\\Software\\Classes\\remotehub, sem administrador) apontando para o `.exe` aberto, a cada
abertura; instalado, apaga essa entrada (`esquema_portatil` em `src/remotehub.rs`). O link continua tendo de vir assinado. Convive com o RustDesk oficial e com a máquina
controlada no mesmo PC.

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
`1.5.3-remotehub.N`) e a **variante** (`maquina`, padrão, ou `tecnico`). Saída (artefato da execução, 30 dias):

- `rustdesk-1.5.3-remotehub.N-windows-x86_64.zip` (máquina) ou `remotehub-tecnico-1.5.3-remotehub.N-windows-x86_64.zip`
  (técnico): a pasta compilada (`rustdesk.exe` ou `RemoteHub.exe`, DLLs, `BUILD-REMOTEHUB.txt`);
- `BUILD.txt`: commit, variante, versões e link da execução;
- `conteudo.sha256`: SHA-256 do executável e das DLLs;
- `SHA256SUMS`.

Na variante `tecnico` o workflow copia antes da compilação o ícone e o logo de `remotehub/tecnico/` para
`flutter/windows/runner/resources/app_icon.ico`, `flutter/assets/{icon.ico,icon.svg,logo.png}` e troca nome e descrição
no `Runner.rc`. Cada variante tem o seu cache do Rust.

O binário sai **sem assinatura de código**. A assinatura (Authenticode do executável e das DLLs) é feita fora do
GitHub, no PC do responsável. Nenhum segredo fica no repositório nem no workflow.

Localmente (Windows, mesmo ambiente do upstream: Rust 1.75, Flutter 3.24.5, LLVM 15, vcpkg `x64-windows-static`):

```
python3 build.py --portable --flutter --skip-portable-pack --hwcodec --vram
cargo test --locked --release --lib --features "$(python3 build.py --portable --flutter --skip-portable-pack --hwcodec --vram --print-features)" -- remotehub::
```

App do técnico: as mesmas linhas com `REMOTEHUB_VARIANTE=tecnico` no ambiente (e os arquivos de marca copiados como no
workflow).

## Atualizar para uma versão nova do RustDesk

```
git fetch upstream --tags
git rebase --onto <tag nova> 1.5.3 remotehub/1.5.3
git grep -n "RemoteHub"
```

Reler a cada versão quem manda cada aviso (`hbbs_http/sync.rs`, `server/connection.rs`, `post_request_` em
`common.rs`): o teste do vetor não percebe um gancho perdido.
