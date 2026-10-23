# FDE-15 — Simulation Lab: especificação exclusiva do MVP web

> **Classificação: LABORATÓRIO — não é obrigação do FDE Core nem dos adaptadores.** Este documento é o único lugar em que os tamanhos dos mapas, o terreno em tiles, o desenho de NPCs e a UI são requisitos diretos. **Relacionados:** [FDE-02](02_mundo_territorios_mapas.md), [FDE-09](09_dashboard_mapas_debug_web.md), [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md) e [FDE-13](13_estrategias_de_integracao_cartografica.md).

## 1. Por que manter um laboratório próprio

Sem a dependência de um jogo comercial, é possível inventar situações extremas, repetir seeds, pausar um tick, injetar eventos e registrar todas as causas. O laboratório não é uma 'versão simplificada de Fallout': é um **harness de pesquisa**, com ambiente sintético e visualização em duas escalas.

A consequência de design é explícita: um recurso ou terreno pode existir aqui e **não existir no próximo mod**. O que deve continuar portável é a dinâmica econômica e institucional, não a representação gráfica.

## 2. Cenário padrão e resolução

- Mapa mundial ortogonal **24×24 células**; resolução parametrizável.
- Quadrante local **32×32 tiles** para uma região selecionada; carregamento sob demanda.
- Três facções: Guarda Regional, Consórcio Água Viva e Mercadores da Sombra.
- **30–50 NPCs persistentes**, incluindo líderes, trabalhadores e independentes.
- Terrenos: planície, floresta, montanha, rio, rural e urbano.
- Recursos demonstrativos: créditos, água tratada, alimentos, combustível, madeira.
- Instalações: poço/purificador, fazenda, oficina, posto de guarda, mercado e depósito.
- Necessidades: saciedade, energia, segurança, socialização, conforto e bem-estar.
- Tick conceitual inicial = uma hora; sistemas podem ter cadências diárias.

Estes parâmetros são **fixtures do laboratório**; nenhum será codificado como constante de domínio no `fde-core`.

## 3. Geração e importação

O ambiente do laboratório pode ser (a) gerado proceduralmente com seed, (b) definido em JSON canônico ou (c) importado de mapas Tiled via conversor. O **formato Tiled não é o formato do Core** e não faz parte da API de modding. A conversão importa apenas atributos de cenário, instalações e conectividade.

Um cenário mínimo declara localizações, adjacências, instalações, potenciais de produção, pontos de spawn e regras de extração. A interface não deve deduzir essas regras da cor/textura do tile.

```yaml
lab_world:
  kind: orthogonal_grid
  width: 24
  height: 24
  quadrant_size: [32, 32]
  seed: 42011
  terrain_rules:
    forest: {potential: [wood], base_movement_cost: 2}
    river: {potential: [raw_water], crossing: bridge_or_ford}
    farm: {potential: [food], requires_facility: farmstead}
  facilities:
    - {id: treatment_01, region: north, type: treatment_plant,
       outputs: [treated_water], requires: [workers, raw_water_access]}
```

Essas propriedades são **inventadas para o laboratório**. `river` sozinho só dá potencial de extração. Uma usina que use `raw_water_access` e trabalhadores pode oferecer água tratada conforme uma receita do cenário.

## 4. Visualização do mundo

O mapa mundial mostra terrenos, locais, influência, controle, instalações e rede viária. Um clique seleciona região, abre inspector e permite entrar no quadrante. Camadas de calor opcionais: escassez, presença de facções, capacidade, risco de crime e bem-estar agregado.

O mapa do quadrante apresenta construções esquemáticas, NPCs geométricos com cores de facção e símbolos adicionais para estado (morto, preso, independente). **Nunca usar somente cor**: contorno, nome e ícone de status permitem acessibilidade e diferenciam independentes de facções.

NPCs são entidades do Core; representações temporárias no browser não têm identidade própria. Sprite animado não substitui NPC persistente.

## 5. Movimento e tempo

No mapa local, usar A* sobre tiles do laboratório para animação e atividades físicas demonstrativas. No mapa mundial, usar grafo de regiões/rotas. Para não duplicar trajetória, o Core ou provedor sintético confirma a nova localização lógica; Phaser apenas interpola entre estados confirmados. Pausar ou esconder a UI não afeta decisões.

Um NPC pode estar em `region A`, `facility market` e `local tile (6,8)` simultaneamente, mas cada posição é derivada da mesma identidade e época. Ao viajar, passa a estado `in_transit`, com origem/destino e conclusão prevista. Transições precisam ser atômicas e não criar clones.

## 6. Rotina e satisfação de necessidades

Uma pessoa independente pode acordar, comprar comida, trabalhar, socializar e descansar. Uma pessoa afiliada também tem necessidades e pode recusar trabalho arriscado quando condições forem inadequadas. O laboratório deve mostrar ao menos uma decisão de urgência, uma decisão econômica e uma decisão relacionada a facção.

A avaliação pode usar utilidade limitada/heurísticas determinísticas com seed controlada. Não implementar modelos generativos de diálogo no MVP; explicabilidade exige regras e inputs registrados.

## 7. Tabelas, inspetores e debug

Visões obrigatórias:

1. **Visão geral:** seed, tick, throughput, número de NPCs, incidentes, eventos.
2. **Mundo:** seleção e camadas temáticas.
3. **Quadrante:** personagens e atividades locais.
4. **Facção:** orçamento, contratos, estoque, liderança, coesão, legitimidade.
5. **NPC:** filiação, trabalho, moradia, necessidades, crenças e ações recentes.
6. **Eventos:** timeline, severidade, entidade, localização, cadeia causal.
7. **Lab Controls:** play/pause/step/N steps, speed, reset, injeção.

Injeções devem gerar comandos com IDs. Não permitir mutação direta do estado pelo inspector. Gráficos históricos podem vir de ECharts; rede de dependências de Cytoscape.js, ambos opcionais até o primeiro corte vertical.

## 8. Cenário de validação integrado

**Tick inicial:** um posto policial possui orçamento e combustível para quatro patrulhas por dia. Consórcio fornece parte da água para a cidade. Mercadores comercializam itens escassos. Comerciantes independentes respondem a preços e segurança.

**Choque 1:** interrupção de combustível faz diminuir patrulhamento. **Efeito:** risco percebido sobe, parte do comércio muda de rota, receitas mudam. **Choque 2:** comandante preso: sucessão e divisão interna. **Efeito:** autorização de operações torna-se mais lenta. **Choque 3:** jogador de laboratório transfere combustível e observa recuperação parcial, com outros gargalos restantes.

Uma cadeia de pelo menos cinco eventos deve ser verificável e clicável. Nada disso precisa existir como animação em jogo real.

## 9. Arquitetura exclusiva de UI

```text
fde-core (Rust puro) ← fde-runtime ← fde-server (Axum/SSE)
                                       ↑
                         Vue dashboard + Phaser
                                  ↑
                       Tiled importer opcional
```

O importador abastece **o cenário sintético**, não configura o Core como engine de tiles. Toda alteração relevante retorna por API validada e aparece em event log. SSE transmite deltas e o frontend faz ressincronização por snapshot após queda de conexão.

## 10. Casos de teste visuais

- Abrir o mapa, trocar de quadrante e retornar não altera hash do Core.
- NPC independente mantém ID, necessidades e ação mesmo fora da tela.
- Destruir ponte no laboratório altera custo do provedor espacial, não diretamente reputação de facção.
- Sem trabalhador/instalação, rio não credita água tratada.
- Aplicar filtro de uma facção não esconde NPCs do processo de simulação; apenas da tela.
- O dashboard acompanha simulação headless via SSE sem Phaser ativo.
- Uma mudança na cor da facção não modifica hostilidade ou afiliação.
- Snapshot carregado reproduz a posição dos NPCs; animações são reconstruídas da posição canônica.

## 11. O que deliberadamente não pertence ao MVP

Clima complexo, navmesh 3D, terreno de jogo comercial, árvores familiares completas, agricultura detalhada, múltiplos servidores, combate tático pleno, pathfinding remoto, sistema de quests, fala gerada por LLM e economia de preços global realista. Adiar esses sistemas protege a razão de existir do projeto: demonstrar causalidade social e organizacional com testes reproduzíveis.

## 12. Critério de pronto

O laboratório é aceito quando um desenvolvedor sem jogo instalado consegue rodar CLI + UI web e reproduzir exatamente os efeitos de escassez, sucessão, decisões de independentes e recuperação, com todos os detalhes causais. Seu mapa não precisa reproduzir a geografia de Fallout, RDR2 ou outro título para cumprir sua função.
