// RemoteHub — "Sobre" do app do técnico (trabalho derivado do RustDesk, AGPL-3.0; ver REMOTEHUB.md).
// Modificado pelo RemoteHub em 2026-12-14.
//
// Só é usado quando isRemoteHubTecnico. O aviso de licença (AGPL-3.0) e o copyright da
// Purslane Tech Pte. Ltd. são obrigatórios e não podem sair daqui.

import 'package:flutter/material.dart';
import 'package:url_launcher/url_launcher.dart';

import '../common.dart';
import '../models/platform_model.dart';
import 'tecnico.dart';

class RemoteHubSobre extends StatelessWidget {
  const RemoteHubSobre({Key? key}) : super(key: key);

  Future<Map<String, String>> _carregar() async {
    final license = await bind.mainGetLicense();
    final version = await bind.mainGetVersion();
    final buildDate = await bind.mainGetBuildDate();
    final myId = await bind.mainGetMyId();
    final apiServer = await bind.mainGetApiServer();
    return {
      'license': license.toString(),
      'version': version.toString(),
      'buildDate': buildDate.toString(),
      'myId': myId.toString(),
      'painel': remoteHubUrlPainel(apiServer) ?? '',
    };
  }

  Future<void> _abrir(String url) async {
    try {
      await launchUrl(Uri.parse(url));
    } catch (e) {
      showToast('Não foi possível abrir o link.');
    }
  }

  @override
  Widget build(BuildContext context) {
    return futureBuilder(future: _carregar(), hasData: (data) {
      final dados = data as Map<String, String>;
      final painel = dados['painel'] ?? '';
      final license = (dados['license'] ?? '').trim();
      final ano = DateTime.now().toString().substring(0, 4);
      final scrollController = ScrollController();
      return SingleChildScrollView(
        controller: scrollController,
        padding: const EdgeInsets.all(20),
        child: Align(
          alignment: Alignment.topLeft,
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 560),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                _cartao('RemoteHub', [
                  _linha('Versão', dados['version'] ?? ''),
                  _linha('Data da compilação', dados['buildDate'] ?? ''),
                  _linha('ID', remoteHubIdAgrupado(dados['myId'] ?? '')),
                ]),
                if (painel.isNotEmpty) ...[
                  const SizedBox(height: 12),
                  _cartao('Links', [
                    _link('Abrir o painel', painel),
                    _link('Termos de uso', '$painel/termos'),
                    _link('Privacidade', '$painel/privacidade'),
                  ]),
                ],
                const SizedBox(height: 12),
                _cartao('Licença', [
                  SelectionArea(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(kRemoteHubAvisoLicenca, style: _estiloPequeno),
                        const SizedBox(height: 6),
                        Text(
                            'Baseado no RustDesk · Copyright © $ano Purslane Tech Pte. Ltd.',
                            style: _estiloPequeno),
                        if (license.isNotEmpty) ...[
                          const SizedBox(height: 6),
                          Text(license, style: _estiloPequeno),
                        ],
                      ],
                    ),
                  ),
                ]),
              ],
            ),
          ),
        ),
      );
    });
  }

  static const TextStyle _estiloPequeno =
      TextStyle(color: kRhTextoSec, fontSize: 12, height: 1.4);

  Widget _cartao(String titulo, List<Widget> filhos) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: Colors.white,
        border: Border.all(color: kRhLinha),
        borderRadius: BorderRadius.circular(6),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(titulo,
              style: const TextStyle(
                  color: kRhTexto, fontSize: 14, fontWeight: FontWeight.w600)),
          const SizedBox(height: 8),
          ...filhos,
        ],
      ),
    );
  }

  Widget _linha(String rotulo, String valor) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 150,
            child: Text(rotulo,
                style: const TextStyle(color: kRhTextoSec, fontSize: 13)),
          ),
          Expanded(
            child: SelectionArea(
              child: Text(valor,
                  style: const TextStyle(
                      color: kRhTexto,
                      fontSize: 13,
                      fontFeatures: kRhNumerosTabulares)),
            ),
          ),
        ],
      ),
    );
  }

  Widget _link(String texto, String url) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: InkWell(
        onTap: () => _abrir(url),
        borderRadius: BorderRadius.circular(4),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 2),
          child: Text(texto,
              style: const TextStyle(
                  color: kRhRoxo,
                  fontSize: 13,
                  decoration: TextDecoration.underline)),
        ),
      ),
    );
  }
}
