# Teste dos clientes RDP

| Opção | ironrdp-viewer 0.2.0 | xfreerdp3 |
|---|---|---|
| Programa em janela | `--remote-app <PROGRAMA>` | `/app:program:<PROGRAMA>` |
| Senha | pergunta no terminal | `/from-stdin:force` |
| Certificado | nenhuma opção achada no `--help` | `/cert:tofu` |
| Pastas | `--drive`, só no Windows | `/drive:<nome>,<caminho>` |

2026-12-27: o Bloco de Notas abriu em janela própria pelo FreeRDP, sem ícone no Dock.
Atalhos, ícones e senha no chaveiro foram adiantados da etapa 2; falta testá-los no Windows.

Com os atalhos: senha pelo chaveiro e ícones extraídos, certo. Dois programas juntos: a conexão nova
assume as janelas da anterior em alguns segundos, sem fechá-las, e cada uma mantém seu atalho.

Word e Excel: documentos com espaço, acento e vírgula no nome abriram com `gio open`.
Falta registrar: acentos ao digitar, copiar e colar, salvar em Documentos, nitidez e som.
