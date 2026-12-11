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

import 'package:flutter/material.dart';
import 'package:flutter_hbb/common/hbbs/hbbs.dart';
import 'package:get/get.dart';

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
      try {
        final resp = await gFFI.userModel.login(LoginRequest(
            username: 'remotehub',
            password: codigo,
            id: await bind.mainGetMyId(),
            uuid: await bind.mainGetUuid(),
            autoLogin: true,
            type: HttpType.kAuthReqTypeAccount));
        if (resp.type == HttpType.kAuthResTypeToken &&
            resp.access_token != null) {
          await bind.mainSetLocalOption(
              key: 'access_token', value: resp.access_token!);
          await bind.mainSetLocalOption(
              key: 'user_info', value: jsonEncode(resp.user ?? {}));
          close(true);
          showToast('Computador vinculado ao RemoteHub.');
          return;
        }
        erro = 'Resposta inesperada do servidor.';
      } on RequestException catch (e) {
        erro = e.cause.isEmpty ? 'Não foi possível vincular.' : e.cause;
      } catch (e) {
        erro = 'Sem conexão com o servidor. Tente de novo.';
      }
      setState(() => emAndamento = false);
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
