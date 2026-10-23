# Faction Dynamics Engine (FDE) — Dossiê técnico v0.2

**Data:** 21 de outubro de 2026 · **Idioma:** português brasileiro · **Estado:** especificação proposta (não implementação)

Este pacote contém **os 10 documentos da versão anterior integralmente revisados, mais 7 novos capítulos**. Não é uma lista de diferenças. A documentação consolida o conceito de um motor Rust de dinâmica entre pessoas, facções, instituições e economia, com laboratório web próprio e adaptadores opcionais para jogos.

## A decisão arquitetural mais importante

> **O FDE Core não exige mundo em tiles, rios, montanhas, geografia, nem exportação do mapa de qualquer jogo.** Seu objeto é simular pessoas, instituições, recursos, dependências, decisões e eventos. Geografia, oportunidades de coleta e conectividade são serviços **opcionais**; mapas 24×24 e quadrantes 32×32 são propriedades do **Simulation Lab**, não do núcleo.

O primeiro mod deve preferir um **grafo semântico de locais** (mercados, assentamentos, bases, estradas conceituais) a extrair toda a geometria do jogo. Esse grafo pode ser construído com um manifesto manual e enriquecido com observações nativas apenas onde APIs comprovadamente permitirem. Consulte [FDE-13](docs/13_estrategias_de_integracao_cartografica.md).

## Quatro camadas e suas fronteiras

| Camada | Faz | Não faz |
|---|---|---|
| **FDE Core** | NPCs, independentes, organizações, cargos, economia abstrata, regras e causalidade | Renderizar, carregar Tiled, exigir água de rios, ler arquivo proprietário de jogo |
| **Environment API (opcional)** | Expor locais, rotas, oportunidades de extração e serviços | Definir governança ou controlar câmera |
| **Game Adapter + Projection** | Traduzir e confirmar observações e efeitos nativos, preservar saves e quests | Assumir mapa completo, duplicar produção econômica |
| **Simulation Lab / Web** | Gerar mapa sintético, exibir personagens, controlar ticks e depurar | Definir regras universais do Core |

## Índice integral — 17 documentos

### Fundamentos e domínio

1. [FDE-01 — Visão, princípios e escopo](docs/01_visao_principios_escopo.md)
2. [FDE-02 — Mundo e mapas do laboratório](docs/02_mundo_territorios_mapas.md)
3. [FDE-03 — NPCs, necessidades e autonomia](docs/03_npcs_necessidades_autonomia.md)
4. [FDE-04 — Facções, governança e ciclo de vida](docs/04_faccoes_governanca_ciclo_de_vida.md)
5. [FDE-05 — Recursos, economia, logística e influência](docs/05_recursos_economia_logistica_influencia.md)
6. [FDE-06 — Polícia, justiça e conflitos](docs/06_justica_policia_conflitos.md)

### Engenharia e produto

7. [FDE-07 — Ticks, eventos, determinismo e causalidade](docs/07_motor_tempo_eventos_determinismo.md)
8. [FDE-08 — Arquitetura Rust, API e persistência](docs/08_arquitetura_rust_api_dados.md)
9. [FDE-09 — Dashboard, mapas e debug](docs/09_dashboard_mapas_debug_web.md)
10. [FDE-10 — Roadmap, testes e integração](docs/10_roadmap_testes_modding_licencas.md)

### Separação arquitetural e integração (novos)

11. [FDE-11 — Fronteiras FDE × ambiente × laboratório × adaptadores](docs/11_fronteiras_fde_laboratorio_adaptadores.md)
12. [FDE-12 — Contratos de ambiente e ontologia de recursos](docs/12_contratos_de_ambiente_e_recursos.md)
13. [FDE-13 — Estratégias para integração de mapas e recomendação](docs/13_estrategias_de_integracao_cartografica.md)
14. [FDE-14 — Protocolo de adaptadores, sincronização e autoridade](docs/14_protocolo_adapter_sincronizacao.md)
15. [FDE-15 — Especificação exclusiva do Simulation Lab / MVP](docs/15_especificacao_exclusiva_laboratorio_mvp.md)
16. [FDE-16 — Fontes técnicas, limitações por jogo, patentes e licenças](docs/16_fontes_riscos_licenciamento.md)
17. [FDE-17 — ADRs, portabilidade e testes de arquitetura](docs/17_decisoes_contratos_testes_de_portabilidade.md)

## Roteiro de leitura recomendado

Se seu objetivo é **iniciar o código**, leia `11 → 12 → 13 → 08 → 07 → 17 → 15`. Os capítulos `03–06` documentam o domínio; `09` especifica o dashboard; `14` orienta a primeira ponte com um jogo. O projeto ainda é uma proposta técnica: APIs e pseudocódigos não indicam componentes implementados.

## Conteúdo adicional

- `leitura/index.html`: site de leitura offline, navegável.
- `examples/headless_scenario.yaml`: uma simulação FDE sem mapa obrigatório.
- `examples/semantic_game_manifest.json`: localidades e conexões sem tiles.
- `examples/lab_world.yaml`: mapa sintético exclusivo do laboratório.
- `CHANGELOG.md`: mudanças conceituais em relação à v0.1.

## Princípios invariantes

- Afiliação, residência, emprego e jurisdição são relações distintas.
- Um NPC independente existe e tem necessidades mesmo sem pertencer a facção.
- Cargo e organização continuam existindo após a morte ou prisão do ocupante.
- Recursos só viram capacidade quando há insumos, pessoal, infraestrutura e acesso apropriados.
- **Aparecer um rio não cria automaticamente água tratada como estoque.**
- A presença de um local no jogo não exige que a engine exporte seus tiles.
- `Unknown` ≠ `Unsupported` ≠ `Known(0)`.
- Observação nativa do jogo é distinta de evento; não duplicar fluxos.
- A aplicação física de efeitos depende de confirmação do adaptador.
- O laboratório/web não modifica regras pelo simples ato de renderizar.

## Publicação e ressalvas

Licenças ainda propostas: Apache-2.0 para código próprio e CC BY-SA 4.0 para documentação original. Esse planejamento não concede direito de uso sobre patentes de terceiros nem autorização para redistribuir arquivos de jogos ou mods. Análise de liberdade de operação e políticas específicas de modding continuam pendentes antes de lançamento.
