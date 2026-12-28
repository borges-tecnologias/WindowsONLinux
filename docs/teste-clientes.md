# Teste dos clientes RDP

| Opção | ironrdp-viewer 0.2.0 | xfreerdp3 |
|---|---|---|
| Programa em janela | `--remote-app <PROGRAMA>` | `/app:program:<PROGRAMA>` |
| Senha | pergunta no terminal | `/from-stdin:force` |
| Certificado | nenhuma opção achada no `--help` | `/cert:tofu` |
| Pastas | `--drive`, só no Windows | `/drive:<nome>,<caminho>` |

Resultados no Word: pendentes.
