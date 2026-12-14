// RemoteHub — app do técnico (trabalho derivado do RustDesk, AGPL-3.0; ver REMOTEHUB.md).
// Modificado pelo RemoteHub em 2026-12-11.
//
// Só vale no build com REMOTEHUB_VARIANTE=tecnico (src/remotehub.rs liga a opção embutida
// `remotehub-tecnico`). No build da máquina controlada nada daqui é usado.
//
// - Links (assinados pela API: exp, n, sig): só `remotehub://<id>?password=…`, `remotehub://parear?codigo=XXXX-XXXX` e
//   `remotehub://`. O core_main (Rust) já recusa o resto antes de a tela abrir; aqui a mesma regra
//   de novo, porque o link também chega pela IPC e pela janela já aberta.
// - Tela inicial sem campo de ID, sem recentes, favoritos nem catálogo: a sessão só nasce no painel.
// - Vincular este computador: código de uso único do painel no campo senha do /api/login
//   (api/src/rustdesk/pareamento.js no RemoteHub).

import 'dart:async';
import 'dart:convert';
import 'dart:ui' show FontFeature;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_hbb/common/hbbs/hbbs.dart';
import 'package:flutter_hbb/desktop/pages/desktop_setting_page.dart';
import 'package:flutter_hbb/desktop/pages/desktop_tab_page.dart';
import 'package:flutter_hbb/utils/multi_window_manager.dart';
import 'package:get/get.dart';
import 'package:url_launcher/url_launcher.dart';

import '../common.dart';
import '../common/widgets/login.dart' show logOutConfirmDialog;
import '../models/platform_model.dart';

/// Mesmo nome de src/remotehub.rs (OPCAO_TECNICO).
const String kRemoteHubOpcaoTecnico = 'remotehub-tecnico';
const String kRemoteHubEsquema = 'remotehub';

/// "Sobre": aviso de trabalho derivado (AGPL-3.0) e onde está o código-fonte correspondente.
const String kRemoteHubAvisoLicenca =
    'RemoteHub: trabalho derivado do RustDesk, modificado pelo RemoteHub e distribuído sob a '
    'GNU AGPL-3.0. Código-fonte: https://github.com/Vitor-Borges27/remotehub-rustdesk';

/// Alfabeto do código de pareamento (igual ao da API do RemoteHub).
const String _kAlfabetoPareamento = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
final RegExp _kIdCatalogo = RegExp(r'^[0-9]{6,15}$');

bool? _tecnico;

/// true no app do técnico.
bool get isRemoteHubTecnico => _tecnico ??=
    bind.mainGetBuildinOption(key: kRemoteHubOpcaoTecnico) == 'Y';

/// `XXXX-XXXX` ou `XXXXXXXX` (maiúsculas ou minúsculas) → `XXXX-XXXX`; senão null.
String? remoteHubCodigoPareamento(String s) {
  var limpo = s;
  if (limpo.length == 9 && limpo[4] == '-') {
    limpo = limpo.substring(0, 4) + limpo.substring(5);
  }
  if (limpo.length != 8) return null;
  limpo = limpo.toUpperCase();
  for (final c in limpo.split('')) {
    if (!_kAlfabetoPareamento.contains(c)) return null;
  }
  return '${limpo.substring(0, 4)}-${limpo.substring(4)}';
}

/// Exatamente estes parâmetros, uma vez cada. A ASSINATURA (exp, n, sig) é conferida no Rust
/// (src/remotehub.rs, `ler_link_tecnico`), no core_main, antes de o link chegar aqui: no Windows o
/// runner chama o core antes de repassar o link à janela aberta. Aqui só a forma, de novo.
bool _soEstes(Map<String, List<String>> q, List<String> nomes) =>
    q.length == nomes.length && nomes.every((n) => q[n]?.length == 1);

String? _ultimoCodigo;
DateTime? _ultimoCodigoEm;

/// Substitui `urlLinkToCmdArgs` no app do técnico. `[]` = só trazer a janela; null = nada a
/// fazer (link recusado, ou pareamento, que abre o diálogo por conta própria).
List<String>? remoteHubLinkToCmdArgs(Uri uri) {
  try {
    if (uri.scheme != kRemoteHubEsquema ||
        uri.userInfo.isNotEmpty ||
        uri.hasPort ||
        uri.hasFragment) {
      return null;
    }
    final alvo = uri.host;
    final caminho = uri.path;
    if (alvo.isEmpty &&
        !uri.hasQuery &&
        caminho.split('').every((c) => c == '/')) {
      return [];
    }
    if (!(caminho.isEmpty || caminho == '/')) return null;
    final q = uri.queryParametersAll;
    if (alvo == 'parear') {
      if (!_soEstes(q, const ['codigo', 'exp', 'n', 'sig'])) return null;
      final codigo = remoteHubCodigoPareamento(q['codigo']!.first);
      if (codigo == null) return null;
      // Na partida o mesmo link chega duas vezes (link inicial e argumentos): um diálogo só.
      final agora = DateTime.now();
      if (_ultimoCodigo == codigo &&
          _ultimoCodigoEm != null &&
          agora.difference(_ultimoCodigoEm!) < const Duration(seconds: 10)) {
        return null;
      }
      _ultimoCodigo = codigo;
      _ultimoCodigoEm = agora;
      Timer(const Duration(seconds: 1), () async {
        await windowOnTop(null);
        remoteHubParearDialog(codigo);
      });
      return null;
    }
    if (!_kIdCatalogo.hasMatch(alvo)) return null;
    if (!_soEstes(q, const ['password', 'exp', 'n', 'sig'])) return null;
    final senha = q['password']!.first;
    if (senha.isEmpty || senha.length > 128) return null;
    return ['--connect', alvo, '--password', senha];
  } catch (e) {
    debugPrint('RemoteHub: link recusado');
    return null;
  }
}

/// Vincula com o código do painel (campo senha do /api/login, uso único, 5 min).
/// null = vinculou; senão, a mensagem de erro. Usada pelo diálogo e pela tela inicial.
Future<String?> remoteHubVincularComCodigo(String codigo) async {
  try {
    final resp = await gFFI.userModel.login(LoginRequest(
        username: 'remotehub',
        password: codigo,
        id: await bind.mainGetMyId(),
        uuid: await bind.mainGetUuid(),
        autoLogin: true,
        type: HttpType.kAuthReqTypeAccount));
    if (resp.type == HttpType.kAuthResTypeToken && resp.access_token != null) {
      await bind.mainSetLocalOption(
          key: 'access_token', value: resp.access_token!);
      await bind.mainSetLocalOption(
          key: 'user_info', value: jsonEncode(resp.user ?? {}));
      return null;
    }
    return 'Resposta inesperada do servidor.';
  } on RequestException catch (e) {
    return e.cause.isEmpty ? 'Não foi possível vincular.' : e.cause;
  } catch (e) {
    return 'Sem conexão com o servidor. Tente de novo.';
  }
}

/// Vincula este computador à conta do técnico com o código do painel (uso único, 5 min).
Future<void> remoteHubParearDialog(String codigoInicial) async {
  final campo = TextEditingController(text: codigoInicial);
  String? erro;
  var emAndamento = false;
  await gFFI.dialogManager.show<bool>((setState, close, context) {
    Future<void> vincular() async {
      if (emAndamento) return;
      final codigo = remoteHubCodigoPareamento(campo.text.trim());
      if (codigo == null) {
        setState(() => erro = 'Código inválido. Use o código de 8 caracteres do painel.');
        return;
      }
      setState(() {
        emAndamento = true;
        erro = null;
      });
      final falha = await remoteHubVincularComCodigo(codigo);
      if (falha == null) {
        close(true);
        showToast('Computador vinculado ao RemoteHub.');
        return;
      }
      setState(() {
        erro = falha;
        emAndamento = false;
      });
    }

    return CustomAlertDialog(
      title: const Text('Vincular este computador'),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const Text(
              'Código de "Vincular este computador" do painel do RemoteHub (vale 5 minutos, uma vez).'),
          const SizedBox(height: 12),
          TextField(
            controller: campo,
            autofocus: true,
            enabled: !emAndamento,
            textCapitalization: TextCapitalization.characters,
            decoration: InputDecoration(labelText: 'Código', errorText: erro),
            onSubmitted: (_) => vincular(),
          ),
          if (emAndamento) const LinearProgressIndicator().marginOnly(top: 8),
        ],
      ),
      actions: [
        dialogButton('Cancelar',
            onPressed: emAndamento ? null : () => close(false),
            isOutline: true),
        dialogButton('Vincular', onPressed: emAndamento ? null : vincular),
      ],
      onSubmit: vincular,
      onCancel: () => close(false),
    );
  });
}

/// Lado direito da tela inicial no app do técnico (no lugar do campo de ID e das listas).
class RemoteHubPainelTecnico extends StatelessWidget {
  const RemoteHubPainelTecnico({Key? key}) : super(key: key);

  @override
  Widget build(BuildContext context) {
    final tema = Theme.of(context).textTheme;
    return Padding(
      padding: const EdgeInsets.all(24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text('RemoteHub', style: tema.titleLarge),
          const SizedBox(height: 8),
          const Text(
              'As sessões são abertas pelo painel do RemoteHub, em Visualizar ou Assumir controle.'),
          const SizedBox(height: 24),
          Obx(() {
            if (gFFI.userModel.userName.value.isEmpty) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  const Text('Este computador não está vinculado à sua conta.'),
                  const SizedBox(height: 12),
                  ElevatedButton(
                    onPressed: () => remoteHubParearDialog(''),
                    child: const Text('Vincular este computador'),
                  ),
                ],
              );
            }
            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('Vinculado a ${gFFI.userModel.accountLabelWithHandle}'),
                const SizedBox(height: 12),
                Row(children: [
                  OutlinedButton(
                    onPressed: () => remoteHubParearDialog(''),
                    child: const Text('Vincular de novo'),
                  ),
                  const SizedBox(width: 8),
                  TextButton(
                    onPressed: logOutConfirmDialog,
                    child: const Text('Sair da conta'),
                  ),
                ]),
              ],
            );
          }),
        ],
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Tela inicial do app do técnico (design: docs/design/app-tecnico-tela-inicial.html do RemoteHub).
// Substitui a tela inicial do RustDesk inteira (desktop_home_page.dart chama `RemoteHubTelaInicial`
// quando `isRemoteHubTecnico`). Cores fixas da identidade RemoteHub; sem sombra, sem degradê.
// ---------------------------------------------------------------------------

const Color _kTinta = Color(0xFF141629);
const Color _kTintaHover = Color(0xFF23264A);
const Color _kTintaBorda = Color(0xFF2E3156);
const Color _kTintaTexto = Color(0xFFC9CBE0);
const Color _kTintaSuave = Color(0xFF8E91B0);
const Color _kRoxo = Color(0xFF4B47D6);
const Color _kRoxoBorda = Color(0xFF6E6BE3);
const Color _kCiano = Color(0xFF19C9E6);
const Color _kFundo = Color(0xFFF6F7FA);
const Color _kLinha = Color(0xFFE1E3EC);
const Color _kCampo = Color(0xFF868AA6);
const Color _kTexto = Color(0xFF141629);
const Color _kTextoSec = Color(0xFF555A78);

const List<FontFeature> _kNumerosTabulares = [FontFeature.tabularFigures()];

/// Cores e números tabulares para as outras telas do app do técnico (Sobre, Configurações).
const Color kRhTinta = _kTinta;
const Color kRhTintaHover = _kTintaHover;
const Color kRhTintaTexto = _kTintaTexto;
const Color kRhRoxo = _kRoxo;
const Color kRhLinha = _kLinha;
const Color kRhTexto = _kTexto;
const Color kRhTextoSec = _kTextoSec;
const Color kRhFundo = _kFundo;
const Color kRhCampo = _kCampo;
const List<FontFeature> kRhNumerosTabulares = _kNumerosTabulares;

/// Tema da área de conteúdo das Configurações (só o app do técnico). Sempre
/// claro, como a tela inicial, mesmo com o app em modo escuro: parte do tema
/// claro do RustDesk (inclusive as extensões de cor que os widgets leem) e
/// troca só as cores e os raios para o visual do RemoteHub.
ThemeData rhTemaConfiguracoes() {
  final base = MyTheme.lightTheme;
  final borda = OutlineInputBorder(
    borderRadius: BorderRadius.circular(4),
    borderSide: const BorderSide(color: _kLinha),
  );
  final bordaFoco = OutlineInputBorder(
    borderRadius: BorderRadius.circular(4),
    borderSide: const BorderSide(color: _kRoxo, width: 1.5),
  );
  final forma = RoundedRectangleBorder(borderRadius: BorderRadius.circular(4));
  Color? preencher(Set<MaterialState> estados) =>
      estados.contains(MaterialState.selected) ? _kRoxo : null;
  return base.copyWith(
    scaffoldBackgroundColor: _kFundo,
    cardColor: Colors.white,
    dividerColor: _kLinha,
    dividerTheme:
        const DividerThemeData(color: _kLinha, space: 1, thickness: 1),
    colorScheme: base.colorScheme.copyWith(
      primary: _kRoxo,
      secondary: _kRoxo,
      background: _kFundo,
      surface: Colors.white,
    ),
    textTheme: base.textTheme.apply(bodyColor: _kTexto, displayColor: _kTexto),
    checkboxTheme: CheckboxThemeData(
      fillColor: MaterialStateProperty.resolveWith(preencher),
      checkColor: MaterialStateProperty.all(Colors.white),
      side: const BorderSide(color: _kCampo, width: 1.5),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(3)),
    ),
    radioTheme: RadioThemeData(
      fillColor: MaterialStateProperty.resolveWith(
          (estados) => preencher(estados) ?? _kCampo),
    ),
    switchTheme: SwitchThemeData(
      thumbColor: MaterialStateProperty.all(Colors.white),
      trackColor: MaterialStateProperty.resolveWith(
          (estados) => preencher(estados) ?? _kCampo),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: Colors.white,
      isDense: true,
      border: borda,
      enabledBorder: borda,
      disabledBorder: borda,
      focusedBorder: bordaFoco,
    ),
    elevatedButtonTheme: ElevatedButtonThemeData(
      style: ElevatedButton.styleFrom(
        backgroundColor: _kRoxo,
        foregroundColor: Colors.white,
        elevation: 0,
        shape: forma,
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        backgroundColor: Colors.white,
        foregroundColor: _kTexto,
        side: const BorderSide(color: _kLinha),
        elevation: 0,
        shape: forma,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        foregroundColor: _kRoxo,
        shape: forma,
      ),
    ),
  );
}

/// `184302557` → `184 302 557`. Sem dígitos (ID ainda não carregado): devolve como veio.
String remoteHubIdAgrupado(String bruto) {
  final d = bruto.replaceAll(RegExp(r'[^0-9]'), '');
  if (d.isEmpty) return bruto;
  final partes = <String>[];
  for (var i = 0; i < d.length; i += 3) {
    partes.add(d.substring(i, i + 3 > d.length ? d.length : i + 3));
  }
  return partes.join(' ');
}

/// URL do painel: o api-server do app (`https://<painel>/rd`) sem o `/rd` final. null se não for https.
String? remoteHubUrlPainel(String apiServer) {
  var s = apiServer.trim();
  while (s.endsWith('/')) {
    s = s.substring(0, s.length - 1);
  }
  if (s.endsWith('/rd')) s = s.substring(0, s.length - 3);
  if (!s.startsWith('https://')) return null;
  return s;
}

/// Deixa o código em maiúsculas e põe o hífen depois do 4º caractere (XXXX-XXXX).
class _FormatadorCodigo extends TextInputFormatter {
  @override
  TextEditingValue formatEditUpdate(
      TextEditingValue antigo, TextEditingValue novo) {
    var s = novo.text.toUpperCase().replaceAll('-', '').replaceAll(' ', '');
    if (s.length > 8) s = s.substring(0, 8);
    if (s.length > 4) s = '${s.substring(0, 4)}-${s.substring(4)}';
    return TextEditingValue(
        text: s, selection: TextSelection.collapsed(offset: s.length));
  }
}

class RemoteHubTelaInicial extends StatefulWidget {
  const RemoteHubTelaInicial({Key? key}) : super(key: key);

  @override
  State<RemoteHubTelaInicial> createState() => _RemoteHubTelaInicialState();
}

class _RemoteHubTelaInicialState extends State<RemoteHubTelaInicial> {
  final TextEditingController _codigo = TextEditingController();
  late final Future<String> _versao;
  String? _erro;
  bool _vinculando = false;

  @override
  void initState() {
    super.initState();
    _versao = bind.mainGetVersion();
  }

  @override
  void dispose() {
    _codigo.dispose();
    super.dispose();
  }

  Future<void> _abrirPainel() async {
    try {
      final url = remoteHubUrlPainel(await bind.mainGetApiServer());
      if (url == null) {
        showToast('Endereço do painel indisponível.');
        return;
      }
      await launchUrl(Uri.parse(url));
    } catch (e) {
      showToast('Não foi possível abrir o painel.');
    }
  }

  Future<void> _vincular() async {
    if (_vinculando) return;
    final codigo = remoteHubCodigoPareamento(_codigo.text.trim());
    if (codigo == null) {
      setState(() => _erro = 'Código inválido. Use o código de 8 caracteres do painel.');
      return;
    }
    setState(() {
      _vinculando = true;
      _erro = null;
    });
    final falha = await remoteHubVincularComCodigo(codigo);
    if (!mounted) return;
    if (falha == null) {
      _codigo.clear();
      showToast('Computador vinculado ao RemoteHub.');
    }
    setState(() {
      _erro = falha;
      _vinculando = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _lateral(),
        Expanded(
          child: Container(
            color: _kFundo,
            child: SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(26, 22, 26, 22),
              child: _principal(),
            ),
          ),
        ),
      ],
    );
  }

  // ------------------------------------------------------------ barra lateral

  Widget _lateral() {
    final instalado = bind.mainIsInstalled();
    final podeInstalar = isWindows && !bind.isDisableInstallation();
    final instalacaoAntiga = podeInstalar && instalado && bind.mainIsInstalledLowerVersion();
    return Container(
      width: 200,
      color: _kTinta,
      padding: const EdgeInsets.fromLTRB(10, 14, 10, 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(8, 2, 8, 14),
            child: Row(children: [
              loadIcon(26),
              const SizedBox(width: 9),
              const Text('RemoteHub',
                  style: TextStyle(
                      color: Colors.white,
                      fontSize: 15,
                      fontWeight: FontWeight.w600)),
            ]),
          ),
          _itemMenu(Icons.home_outlined, 'Início', ativo: true, onTap: () {}),
          _itemMenu(Icons.desktop_windows_outlined, 'Abrir o painel',
              onTap: _abrirPainel),
          _itemMenu(Icons.settings_outlined, 'Configurações',
              onTap: () => DesktopTabPage.onAddSetting()),
          _itemMenu(Icons.info_outline, 'Sobre',
              onTap: () =>
                  DesktopTabPage.onAddSetting(initialPage: SettingsTabKey.about)),
          const Spacer(),
          if (podeInstalar && !instalado)
            _quadroInstalar('Rodando sem instalar.', 'Instalar', () async {
              await rustDeskWinManager.closeAllSubWindows();
              bind.mainGotoInstall();
            }),
          if (instalacaoAntiga)
            _quadroInstalar('Instalação em versão mais antiga.', 'Atualizar',
                () async {
              await rustDeskWinManager.closeAllSubWindows();
              bind.mainUpdateMe();
            }),
          _situacao(),
          FutureBuilder<String>(
            future: _versao,
            builder: (context, snap) {
              if (!snap.hasData) return const SizedBox.shrink();
              return Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12),
                child: Text('Versão ${snap.data}',
                    style: const TextStyle(
                        color: _kTintaSuave,
                        fontSize: 12,
                        fontFeatures: _kNumerosTabulares)),
              );
            },
          ),
        ],
      ),
    );
  }

  Widget _itemMenu(IconData icone, String texto,
      {bool ativo = false, required VoidCallback onTap}) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(6),
        hoverColor: ativo ? Colors.transparent : _kTintaHover,
        child: Container(
          height: 36,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          decoration: BoxDecoration(
              color: ativo ? _kRoxo : Colors.transparent,
              borderRadius: BorderRadius.circular(6)),
          child: Row(children: [
            Icon(icone, size: 18, color: ativo ? Colors.white : _kTintaTexto),
            const SizedBox(width: 10),
            Text(texto,
                style: TextStyle(
                    color: ativo ? Colors.white : _kTintaTexto, fontSize: 13)),
          ]),
        ),
      ),
    );
  }

  Widget _quadroInstalar(String texto, String botao, VoidCallback onTap) {
    return Container(
      margin: const EdgeInsets.fromLTRB(2, 0, 2, 8),
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
          border: Border.all(color: _kTintaBorda),
          borderRadius: BorderRadius.circular(6)),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(texto,
              style: const TextStyle(color: _kTintaTexto, fontSize: 12)),
          const SizedBox(height: 8),
          SizedBox(
            height: 32,
            child: OutlinedButton(
              onPressed: onTap,
              style: OutlinedButton.styleFrom(
                foregroundColor: Colors.white,
                side: const BorderSide(color: _kRoxoBorda),
                shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(5)),
                padding: EdgeInsets.zero,
              ),
              child: Text(botao,
                  style: const TextStyle(
                      color: Colors.white,
                      fontSize: 13,
                      fontWeight: FontWeight.w600)),
            ),
          ),
        ],
      ),
    );
  }

  Widget _situacao() {
    return Container(
      margin: const EdgeInsets.fromLTRB(2, 0, 2, 10),
      padding: const EdgeInsets.all(10),
      decoration: const BoxDecoration(
          border: Border(top: BorderSide(color: _kTintaBorda))),
      child: Obx(() {
        final vinculado = gFFI.userModel.userName.value.isNotEmpty;
        final nome = gFFI.userModel.displayNameOrUserName;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(children: [
              Container(
                width: 8,
                height: 8,
                decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: vinculado ? _kCiano : Colors.transparent,
                    border: vinculado
                        ? null
                        : Border.all(color: _kTintaSuave, width: 2)),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Text(vinculado ? 'Pronto para atender' : 'Não vinculado',
                    style: const TextStyle(color: Colors.white, fontSize: 13)),
              ),
            ]),
            if (vinculado && nome.isNotEmpty)
              Padding(
                padding: const EdgeInsets.only(left: 16, top: 3),
                child: Text(nome,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: _kTintaSuave, fontSize: 12)),
              ),
          ],
        );
      }),
    );
  }

  // ----------------------------------------------------------- área principal

  Widget _principal() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const Text('Início',
            style: TextStyle(
                color: _kTexto, fontSize: 18, fontWeight: FontWeight.w600)),
        const SizedBox(height: 16),
        _tituloSecao('Este computador'),
        _bloco(child: _blocoId()),
        Obx(() {
          final vinculado = gFFI.userModel.userName.value.isNotEmpty;
          return vinculado ? _secaoVinculo() : _secaoVincular();
        }),
      ],
    );
  }

  Widget _tituloSecao(String texto) => Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: Text(texto,
            style: const TextStyle(
                color: _kTexto, fontSize: 13, fontWeight: FontWeight.w600)),
      );

  Widget _bloco({required Widget child}) => Container(
        width: double.infinity,
        margin: const EdgeInsets.only(bottom: 18),
        decoration: BoxDecoration(
            color: Colors.white,
            border: Border.all(color: _kLinha),
            borderRadius: BorderRadius.circular(6)),
        child: child,
      );

  Widget _blocoId() {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
      child: AnimatedBuilder(
        animation: gFFI.serverModel,
        builder: (context, _) {
          final bruto = gFFI.serverModel.serverId.text;
          return Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              Flexible(
                child: Text(remoteHubIdAgrupado(bruto),
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                        color: _kTexto,
                        fontSize: 26,
                        fontWeight: FontWeight.w600,
                        letterSpacing: 0.4,
                        fontFeatures: _kNumerosTabulares)),
              ),
              const SizedBox(width: 12),
              SizedBox(
                height: 32,
                child: OutlinedButton.icon(
                  onPressed: () {
                    final d = bruto.replaceAll(RegExp(r'[^0-9]'), '');
                    if (d.isEmpty) return;
                    Clipboard.setData(ClipboardData(text: d));
                    showToast('ID copiado.');
                  },
                  icon: const Icon(Icons.copy_outlined, size: 15),
                  label: const Text('Copiar ID', style: TextStyle(fontSize: 13)),
                  style: OutlinedButton.styleFrom(
                    foregroundColor: _kTexto,
                    side: const BorderSide(color: _kCampo),
                    shape: RoundedRectangleBorder(
                        borderRadius: BorderRadius.circular(5)),
                    padding: const EdgeInsets.symmetric(horizontal: 12),
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }

  Widget _secaoVincular() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _tituloSecao('Vincular à sua conta'),
        _bloco(
          child: Padding(
            padding: const EdgeInsets.all(14),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text('Código de vínculo',
                    style: TextStyle(
                        color: _kTexto,
                        fontSize: 12,
                        fontWeight: FontWeight.w600)),
                const SizedBox(height: 6),
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SizedBox(
                      width: 180,
                      child: TextField(
                        controller: _codigo,
                        enabled: !_vinculando,
                        inputFormatters: [_FormatadorCodigo()],
                        textCapitalization: TextCapitalization.characters,
                        onSubmitted: (_) => _vincular(),
                        style: const TextStyle(
                            color: _kTexto,
                            fontSize: 15,
                            letterSpacing: 2,
                            fontFeatures: _kNumerosTabulares),
                        decoration: InputDecoration(
                          hintText: 'XXXX-XXXX',
                          hintStyle: const TextStyle(
                              color: _kCampo, fontSize: 15, letterSpacing: 2),
                          isDense: true,
                          contentPadding: const EdgeInsets.symmetric(
                              horizontal: 10, vertical: 10),
                          border: OutlineInputBorder(
                              borderRadius: BorderRadius.circular(5),
                              borderSide: const BorderSide(color: _kCampo)),
                          enabledBorder: OutlineInputBorder(
                              borderRadius: BorderRadius.circular(5),
                              borderSide: const BorderSide(color: _kCampo)),
                          focusedBorder: OutlineInputBorder(
                              borderRadius: BorderRadius.circular(5),
                              borderSide:
                                  const BorderSide(color: _kRoxo, width: 2)),
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    SizedBox(
                      height: 38,
                      child: ElevatedButton(
                        onPressed: _vinculando ? null : _vincular,
                        style: ElevatedButton.styleFrom(
                          backgroundColor: _kRoxo,
                          foregroundColor: Colors.white,
                          elevation: 0,
                          shape: RoundedRectangleBorder(
                              borderRadius: BorderRadius.circular(5)),
                          padding: const EdgeInsets.symmetric(horizontal: 18),
                        ),
                        child: const Text('Vincular',
                            style: TextStyle(
                                fontSize: 13, fontWeight: FontWeight.w600)),
                      ),
                    ),
                  ],
                ),
                if (_vinculando)
                  const Padding(
                    padding: EdgeInsets.only(top: 8),
                    child: LinearProgressIndicator(minHeight: 2),
                  ),
                if (_erro != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Text(_erro!,
                        style: const TextStyle(
                            color: Color(0xFFB3261E), fontSize: 12)),
                  ),
                const SizedBox(height: 8),
                const Text('Gere em Meus aparelhos, no painel. Vale por 5 minutos.',
                    style: TextStyle(color: _kTextoSec, fontSize: 12)),
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _secaoVinculo() {
    final nome = gFFI.userModel.accountLabelWithHandle;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _tituloSecao('Vínculo'),
        _bloco(
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
            child: Row(children: [
              const SizedBox(
                  width: 116,
                  child: Text('Conta',
                      style: TextStyle(color: _kTextoSec, fontSize: 13))),
              Expanded(
                child: Text(nome,
                    style: const TextStyle(color: _kTexto, fontSize: 13)),
              ),
            ]),
          ),
        ),
        // "Vinculado em" não aparece: o app não guarda essa data.
        TextButton(
          onPressed: logOutConfirmDialog,
          style: TextButton.styleFrom(foregroundColor: _kTextoSec),
          child: const Text('Desvincular', style: TextStyle(fontSize: 13)),
        ),
      ],
    );
  }
}
