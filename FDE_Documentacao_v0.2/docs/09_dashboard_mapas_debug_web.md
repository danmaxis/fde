# FDE-09 — Dashboard web, mapas, observabilidade e debug

> **Escopo principal:** dashboard do laboratório e monitor opcional; não é parte do FDE Core. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Interface do laboratório**  
> A interface é obrigatória para o MVP; não é a engine nem a fonte canônica das regras.

## 1. Objetivo de experiência

O dashboard deve permitir **entender o estado do mundo, controlar o tempo, inspecionar pessoas e instituições e explicar a causa de mudanças importantes**. A experiência visual combina duas escalas: mapa do mundo com produção por terreno, e quadrante com personagens geométricos, atividades e necessidades estilo The Sims 1. A interface usa componentes reutilizáveis; não deve virar um jogo completo de construção, combate ou narrativa antes de validar o FDE.

## 2. Stack recomendada

- **Vue 3 + TypeScript + Vite:** estrutura dos painéis e estado da UI.
- **Phaser:** mapa do mundo, tiles do quadrante, câmeras, zoom, seleção e sprites simples; mantém apenas estado visual e interpolação.
- **Tiled:** autoria de cenários e tiles, com importação para esquema do core; não necessário em runtime.
- **Axum REST + SSE:** snapshots, comandos, eventos e notificações; SSE é suficiente porque o fluxo frequente é majoritariamente servidor → cliente, enquanto controles usam HTTP.
- **ECharts/Cytoscape.js:** opções futuras para gráficos e relações; começar com gráficos e tabelas simples se isso reduzir o setup.

Alternativa: PixiJS no lugar de Phaser se desejarmos reduzir abstrações gráficas. Decisão por spike: mundo 24×24, quadrante 32×32, 50 NPCs e seleção sem lógica duplicada.

## 3. Navegação do produto

```text
[Visão geral] [Mapa do mundo] [Quadrante] [Facções]
[NPCs] [Economia] [Instituições] [Eventos] [Debug]
```

**Barra superior persistente:** nome do cenário, tick/dia/hora, status running/paused, seed, velocidade, latência do SSE e botões `Play / Pause / +1 tick / +N / Reset`.

**Visão geral:** total de NPCs e independentes, facções ativas, recursos agregados, crises atuais, instituições sem liderança e métricas de saúde do runtime. Gráficos com eixo temporal do tick, sem inferência enganosa de taxas por segundo real.

## 4. Mapa do mundo

Renderizar topografia simplificada: planície, floresta, montanha, rio, rural, urbano; rotas e pontes; assentamentos; ícones e contornos de organizações. Camadas alternáveis:

1. Terreno e infraestrutura.
2. Produção, recursos e estoques regionais.
3. Presença e controle de organizações.
4. Jurisdição policial/judiciária.
5. Segurança e risco percebido de rotas.
6. Necessidades agregadas e migração.
7. Fluxos comerciais e gargalos.
8. Eventos recentes por território.

Ao selecionar região, mostrar `RegionInspector` (produção potencial, produção real, estoques, população independente/filiada, instalações, facções presentes e rotas). Botão **Abrir quadrante** usa `RegionId` e conserva o tick.

## 5. Mapa de quadrante

Tilemap ortogonal top-down com dimensão sugerida 32×32. Renderizar construções rudimentares, objetos de serviço, NPCs como formas geométricas coloridas por afiliação; independentes têm visual neutro e identificação acessível por texto. NPC selecionado mostra nome, cargo, local de trabalho, estado, necessidade principal, atividade, intenção, caminho e último evento.

A posição renderizada pode interpolar dois snapshots de movimento; decisões e colisões continuam no Rust. Não iniciar ou parar decisões com `cameraVisible=true`; se não houver dados de detalhe, projetar posição simplificada estável.

## 6. Inspetores detalhados

### NPC inspector

Mostrar necessidades (saciedade, energia, segurança percebida, sociabilidade, conforto, bem-estar), dinheiro, inventário, saúde, filiação opcional, emprego, casa, papel institucional, relações, crenças relevantes, atividade atual, ações factíveis rejeitadas/aceitas e histórico. **Diferenciar claramente fato, percepção e intenção.**

### Faction inspector

Estoques por região, receitas e despesas, capacidade operacional, gargalos, cargos e ocupantes, reservas, coesão, legitimidade, grupos internos, acordos e dependências. Indicar se o cenário permite facções `fixed`, `internal_only` ou `dynamic`.

### Legal inspector

Casos abertos, fase, órgão competente, recursos disponíveis, ordens emitidas/executadas, pessoa e cargo relacionados; visibilidade condicionada ao modo debug. Não representar simples denúncia como culpa estabelecida.

## 7. Event Timeline e Causality Inspector

Todo evento crítico pode ser filtrado por tick, região, organização, NPC, tipo, severidade e `rule_id`. Ao clicar, mostrar:

- **O que aconteceu:** texto curto + dados estruturados.
- **Por que:** fatos/condições avaliadas, regras, custos e gargalos.
- **O que mudou:** atributos antes/depois, estoques, capacidades.
- **De onde veio:** causas anteriores (`caused_by`), incluindo múltiplas causas.
- **O que desencadeou:** efeitos posteriores observados e vinculados.

Exemplo:

```text
Tick 211: NPC-13 deixou a Guarda
  ↳ confiança abaixo do limite
    ↳ salários atrasados por 3 ciclos
      ↳ créditos insuficientes
        ↳ remessa vendida não foi entregue
          ↳ ponte da região 4 bloqueada
```

A árvore exibida é derivada dos eventos e de suas relações; a UI não inventa explicações com base em correlação visual.

## 8. Debug e intervenções

A barra de debug permite, com confirmação e registro de auditoria:

- injetar recursos ou simular transferência entre entidades;
- definir um bloqueio de rota;
- matar/prender/libertar NPC de teste;
- alterar reputação/crença segundo ação explícita;
- abrir/fechar instituições e ajustar capacidade em modo de desenvolvimento;
- exportar snapshot e comando/event log;
- reiniciar com outra seed ou comparar duas execuções.

Comandos devem passar por endpoint versionado, schema e validador de domínio. O dashboard não pode alterar diretamente o objeto de NPC. Endpoints dev ficam em `127.0.0.1` por padrão; alerta visível caso configuração de bind seja alterada.

## 9. Fluxo de dados web

```mermaid
sequenceDiagram
  participant UI as Browser Vue/Phaser
  participant API as Axum
  participant RT as Runtime
  participant CORE as Rust Core
  UI->>API: GET /simulation/state
  API->>RT: snapshot de leitura
  RT-->>UI: JSON estado inicial
  UI->>API: GET /stream (SSE)
  UI->>API: POST /simulation/step
  API->>RT: comando validado
  RT->>CORE: step(comando)
  CORE-->>RT: eventos + diff + hash
  RT-->>UI: SSE tick/state_delta
  UI->>API: GET /events/{id}/causes
  API-->>UI: grafo causal
```

O cliente compara `state_version`; se perder eventos ou reconectar após reinício, solicita novo snapshot em vez de confiar em deltas incompletos. UI pode reduzir FPS e agrupar renders sem eliminar eventos auditáveis.

## 10. Desempenho e acessibilidade

Renderizar somente região/tiles visíveis quando necessário; não criar componentes Vue para cada tile ou NPC no mapa. Usar Phaser canvas/WebGL e overlays HTML para detalhes. Estados de cores devem ter rótulos/ícones alternativos; tabelas navegáveis; texto legível. Meta inicial de UX: controle perceptivelmente responsivo com 50 NPCs, sem exigir GPU dedicada ou serviço externo.

## 11. Critérios de aceitação

1. Executar/passar/avançar exatamente um tick funciona sem refresh.
2. Mundo e quadrante representam o mesmo estado e região selecionada.
3. Alterar câmera ou abrir inspetor não avança tick.
4. Seleção de NPC apresenta necessidade crítica, vínculo e atividade corretos.
5. Timeline mostra evento de escassez e consequência de patrulha com causa rastreável.
6. Desconexão SSE é exibida e recuperada por ressincronização.
7. Debug registra transferência com ID de comando e regra aplicada.
8. Cor de facção jamais substitui relação real de hostilidade.
9. É possível exportar snapshot para reproduzir o cenário.

## 12. Decisões abertas

Detalhamento de interação do mapa, biblioteca de gráficos, mecanismo de seleção/touch, séries históricas em memória vs. disco, e visualização de fluxos logísticos são decisões de UI, não bloqueios arquiteturais do core. Ver [FDE-08](08_arquitetura_rust_api_dados.md).


## 13. Duas modalidades distintas de visualização

**Lab Mode:** mapas 24×24 e quadrante 32×32, terreno gerado ou importado, sprites geométricos, pathfinding sintético e camadas de calor. **Mod Monitor Mode:** grafo semântico de lugares e facções, linhas temporais, indicadores e listas de NPCs; mapa de terreno somente se o adaptador o fornecer. O dashboard não deve construir um mapa falsamente fiel de Fallout 4/RDR2 por interpolação inventada. Layout de rede automático é uma visualização **esquemática**.

Em ambos os casos, Vue/Phaser consomem projeções e comandos validados; não influem nas regras do Core. Uma tela 'mapa indisponível' com grafo de localidades é estado normal de um mod compatível. Ver [FDE-13](13_estrategias_de_integracao_cartografica.md) e [FDE-15](15_especificacao_exclusiva_laboratorio_mvp.md).
