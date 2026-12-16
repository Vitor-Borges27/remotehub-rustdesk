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
    final c = RhCores.of(context);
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
                _cartao(c, 'RemoteHub', [
                  _linha(c, 'Versão', dados['version'] ?? ''),
                  _linha(c, 'Data da compilação', dados['buildDate'] ?? ''),
                  _linha(c, 'ID', remoteHubIdAgrupado(dados['myId'] ?? '')),
                ]),
                if (painel.isNotEmpty) ...[
                  const SizedBox(height: 12),
                  _cartao(c, 'Links', [
                    _link(c, 'Abrir o painel', painel),
                    _link(c, 'Termos de uso', '$painel/termos'),
                    _link(c, 'Privacidade', '$painel/privacidade'),
                  ]),
                ],
                const SizedBox(height: 12),
                _cartao(c, 'Licença', [
                  SelectionArea(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(kRemoteHubAvisoLicenca, style: _estiloPequeno(c)),
                        const SizedBox(height: 6),
                        Text(
                            'Baseado no RustDesk · Copyright © $ano Purslane Tech Pte. Ltd.',
                            style: _estiloPequeno(c)),
                        if (license.isNotEmpty) ...[
                          const SizedBox(height: 6),
                          Text(license, style: _estiloPequeno(c)),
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

  static TextStyle _estiloPequeno(RhCores c) =>
      TextStyle(color: c.textoSec, fontSize: 12, height: 1.4);

  Widget _cartao(RhCores c, String titulo, List<Widget> filhos) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: c.superficie,
        border: Border.all(color: c.linha),
        borderRadius: BorderRadius.circular(6),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(titulo,
              style: TextStyle(
                  color: c.texto, fontSize: 14, fontWeight: FontWeight.w600)),
          const SizedBox(height: 8),
          ...filhos,
        ],
      ),
    );
  }

  Widget _linha(RhCores c, String rotulo, String valor) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 150,
            child: Text(rotulo,
                style: TextStyle(color: c.textoSec, fontSize: 13)),
          ),
          Expanded(
            child: SelectionArea(
              child: Text(valor,
                  style: TextStyle(
                      color: c.texto,
                      fontSize: 13,
                      fontFeatures: kRhNumerosTabulares)),
            ),
          ),
        ],
      ),
    );
  }

  Widget _link(RhCores c, String texto, String url) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: InkWell(
        onTap: () => _abrir(url),
        borderRadius: BorderRadius.circular(4),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 2),
          child: Text(texto,
              style: TextStyle(
                  color: c.destaque,
                  fontSize: 13,
                  decoration: TextDecoration.underline)),
        ),
      ),
    );
  }
}
